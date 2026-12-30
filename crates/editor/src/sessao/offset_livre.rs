//! Contorno paralelo no modo de edição do modelo livre (2C, parte D): a ferramenta Offset (F). Imita o Puxar: o primeiro
//! clique pega a face sob o cursor e guarda o ponto do clique; o segundo grava. A distância vem do cursor (no plano da
//! face, até o lado mais perto do contorno: para dentro se o cursor está dentro dele, para fora se está fora; arredondada
//! para 1 mm; captura exata vale exata), ou da medida digitada (positiva no sentido do cursor, negativa no contrário;
//! sem movimento, para dentro).
//!
//! A conta do contorno é do `modelo_livre` (`desenho::contorno_paralelo`, e a mesma `pontos_do_contorno_paralelo_de`
//! para a prévia). Aqui ficam a face pega, a distância e a tela. O contorno é guardado ao pegar a face: a prévia não
//! copia o modelo a cada movimento.

use std::sync::Arc;

use modelo_livre::AlvosLivres;
use modelo_livre::DVec3;
use modelo_livre::desenho::{self, ErroDesenho};
use vista3d::matematica::{dot, escalar, normalizar, somar, subtrair};

use super::Sessao;
use super::desenho_livre::PRAZO_DA_ACAO;
use super::edicao_livre::Pecas;
use super::puxar_livre::{
    COR_DA_PREVIA, FaceDoClique, MENSAGEM_NAO_MEDE, ZONA_MORTA_PX, do_contorno_da_face,
    face_do_clique, normal_no_mundo, numero_da_distancia_mm,
};
use crate::inferencia::{self, Captura, TipoCaptura};
use crate::medida::formatar_mm;

/// O nome do passo de desfazer de um contorno gravado.
pub(crate) const NOME_DO_PASSO_OFFSET: &str = "Contorno paralelo";

/// Abaixo deste ângulo (graus) entre o raio e o plano da face, o cursor não mede a distância (D2). É o ângulo do raio
/// com o plano, não com a normal: quase de perfil, o raio não diz a distância no plano.
const ANGULO_DO_PLANO_GRAUS: f64 = 15.0;

/// Folga (m) da captura exata: a distância dela ao contorno só vale como exata acima disto (0,01 mm).
const FOLGA_EXATA_M: f64 = 1e-5;

/// Tolerância (m) para a captura estar no plano da face (o mesmo do encosto exato do Puxar).
const TOLERANCIA_DO_PLANO_M: f64 = 1e-6;

/// Uma face pega pelo primeiro clique, com o que o contorno precisa. Metros do objeto, exceto onde se diz.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PegadaOffset {
    /// O id da face no núcleo.
    pub(crate) face: u32,
    /// A normal da face, unitária, para fora.
    pub(crate) normal: DVec3,
    /// O ponto do clique, no plano da face (o raio do clique acertou ali).
    pub(crate) clique: DVec3,
    /// O pixel do clique: a zona morta (`ZONA_MORTA_PX`) se mede a partir dele.
    pub(crate) pixel_do_clique: (f64, f64),
    /// O contorno externo da face, na ordem dos lados (a conta do deslocamento usa estes pontos).
    pub(crate) contorno: Vec<DVec3>,
    /// A última distância que o cursor deu, com sinal (positiva para dentro). Vale quando o raio não mede.
    pub(crate) ultima_do_cursor: f64,
}

/// O estado do Offset no modo de edição, guardado junto do modo (como o do Puxar).
#[derive(Debug, Default)]
pub(crate) struct EstadoDoOffset {
    /// A face pega, se o primeiro clique já foi dado.
    pub(crate) pegada: Option<PegadaOffset>,
    /// A face sob o cursor antes do clique (destacada), fora de uma pegada.
    pub(crate) sob_cursor: Option<u32>,
    /// Os alvos da geometria em que a face foi pega. Se a geometria muda, o estado larga.
    pub(crate) alvos: Option<Arc<AlvosLivres>>,
    /// A última gravação foi recusada: o rodapé diz para escolher uma distância menor, até o próximo movimento ou tecla.
    pub(crate) recusado: bool,
    /// A última gravação deu certo: a mensagem "Contorno a ..." fica na faixa até uma tecla ou uma face pega.
    pub(crate) gravado: bool,
}

/// Se a frase é a da recusa por não caber (`ErroDesenho::NaoCabe`), a única que pede uma distância menor.
fn e_nao_cabe(frase: &str) -> bool {
    frase == ErroDesenho::NaoCabe.to_string()
}

/// O sinal de um lado: positivo para dentro do contorno, negativo para fora.
fn sinal_do_lado(dentro: bool) -> f64 {
    if dentro { 1.0 } else { -1.0 }
}

/// O lado de uma distância (positiva é para dentro).
fn lado_do_offset(metros: f64) -> &'static str {
    if metros > 0.0 {
        "para dentro"
    } else {
        "para fora"
    }
}

/// O sentido em que a medida digitada vai: o do cursor (para dentro, sem movimento ou com o cursor dentro).
fn sentido_do_offset(pegada: &PegadaOffset) -> f64 {
    if pegada.ultima_do_cursor < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// O texto da distância no rodapé: "Distância: 50 mm para dentro". Sem sinal: o lado diz o sentido.
fn texto_da_distancia_offset(metros: f64) -> String {
    if metros.abs() < 1e-12 {
        return format!("Distância: {}", formatar_mm(0.0));
    }
    format!(
        "Distância: {} mm {}",
        numero_da_distancia_mm(metros),
        lado_do_offset(metros)
    )
}

/// Se a captura é uma ponta, um meio ou uma aresta que não é do contorno da própria face e está no plano dela: a
/// distância dela ao contorno é exata (D2).
fn e_captura_exata(pecas: &Pecas, pegada: &PegadaOffset, c: &Captura) -> bool {
    // Um ponto ou uma linha-guia conta sem a condição do contorno (ela não é aresta da face).
    let guia = matches!(c.tipo, TipoCaptura::PontoGuia | TipoCaptura::Guia);
    let ponta_meio_ou_aresta = matches!(
        c.tipo,
        TipoCaptura::Ponta | TipoCaptura::Meio | TipoCaptura::Aresta
    ) && !do_contorno_da_face(pecas, pegada.face, c.alvo);
    (guia || ponta_meio_ou_aresta)
        && (c.ponto_objeto - pegada.clique).dot(pegada.normal).abs() <= TOLERANCIA_DO_PLANO_M
}

/// O contorno externo de `face` no objeto (metros, na ordem dos lados), a partir dos alvos da malha. `None` se a face não
/// existe ou o contorno tem menos de três vértices.
fn contorno_da_face(pecas: &Pecas, face: u32) -> Option<Vec<DVec3>> {
    let f = pecas.alvos.face(face)?;
    let pontos: Vec<DVec3> = f
        .contorno
        .iter()
        .map(|v| pecas.alvos.vertice(*v).map(|vt| vt.ponto))
        .collect::<Option<_>>()?;
    (pontos.len() >= 3).then_some(pontos)
}

/// A medida que o cursor dá, em metros com sinal (positiva para dentro). Dentro da zona morta do clique, zero, sem lado
/// escolhido. Captura exata (`e_captura_exata`): a distância dela ao contorno. Senão, o cursor no plano da face, até o
/// lado mais perto, arredondado para 1 mm. `None` se o raio é quase paralelo ao plano (menos de 15°): quem chama mantém
/// a última.
pub(crate) fn medida_do_cursor(
    pecas: &Pecas,
    pegada: &PegadaOffset,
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
    if let Some(c) = captura
        && e_captura_exata(pecas, pegada, c)
        && let Some((d, dentro)) = desenho::distancia_ao_contorno(&pegada.contorno, c.ponto_objeto)
        && d > FOLGA_EXATA_M
    {
        return Some(sinal_do_lado(dentro) * d);
    }
    let (w, h) = pecas.viewport;
    let raio = pecas.camera.raio_do_pixel(pos.0, pos.1, w, h)?;
    let t = pecas.transformacao;
    let dir = normalizar(raio.direcao);
    let n = normal_no_mundo(pecas, pegada.normal);
    let p0 = inferencia::mundo_de_metros(&t, pegada.clique);
    let denom = dot(n, dir);
    if denom.abs() < ANGULO_DO_PLANO_GRAUS.to_radians().sin() {
        return None;
    }
    // O raio contra o plano da face, em mm no mundo (a conta é toda em mm, e a volta é em metros do objeto).
    let s = dot(n, subtrair(p0, raio.origem)) / denom;
    if !s.is_finite() || s <= 0.0 {
        return None;
    }
    let no_plano = inferencia::ponto_objeto_de_mundo(&t, somar(raio.origem, escalar(dir, s)));
    let (d, dentro) = desenho::distancia_ao_contorno(&pegada.contorno, no_plano)?;
    Some(sinal_do_lado(dentro) * (d * 1000.0).round() / 1000.0)
}

/// As linhas da prévia do contorno, em mm no mundo.
fn linhas_do_contorno(pecas: &Pecas, pontos: &[DVec3]) -> Vec<vista3d::Linha3d> {
    let t = pecas.transformacao;
    let n = pontos.len();
    (0..n)
        .map(|i| vista3d::Linha3d {
            a: inferencia::mundo_de_metros(&t, pontos[i]),
            b: inferencia::mundo_de_metros(&t, pontos[(i + 1) % n]),
            cor: COR_DA_PREVIA,
        })
        .collect()
}

impl Sessao {
    /// Um clique com Offset: sem face pega, pega a face sob o cursor; com ela, grava a distância do cursor.
    pub(crate) fn clicar_offset(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_offset_com(pos, captura);
    }

    /// O clique do Offset com a captura dada: a do cursor, ou a do aperto de um arrasto.
    pub(crate) fn clicar_offset_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        self.esquecer_o_gravado_offset();
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let pegada = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.offset.pegada.clone());
        match pegada {
            None => self.pegar_face_offset(&pecas, pos, captura),
            Some(pegada) => {
                let cru = medida_do_cursor(&pecas, &pegada, captura.as_ref(), pos);
                let metros = cru.unwrap_or(pegada.ultima_do_cursor);
                if metros.abs() < 1e-12 {
                    self.mensagem = if cru.is_none() {
                        MENSAGEM_NAO_MEDE.to_owned()
                    } else {
                        "Mova o cursor para indicar a distância.".to_owned()
                    };
                    return;
                }
                self.gravar_offset(metros);
            }
        }
    }

    /// O primeiro clique: pega a face sob o cursor e guarda o contorno dela e o ponto do clique.
    fn pegar_face_offset(&mut self, pecas: &Pecas, pos: (f64, f64), captura: Option<Captura>) {
        if captura.is_none() {
            self.mensagem = "Aponte para uma face deste modelo.".to_owned();
            return;
        }
        let regra = self.regra_de_grupo();
        let (face, ponto_do_acerto) = match face_do_clique(pecas, regra, pos) {
            FaceDoClique::Pega(face, ponto) => (face, ponto),
            FaceDoClique::Recusada(_) => {
                self.mensagem = super::grupos_livres::frase_de_recusa(regra).to_owned();
                // O movimento que vem logo depois do clique não a apaga.
                self.guardar_aviso_do_comando();
                return;
            }
            FaceDoClique::Nenhuma | FaceDoClique::Componente => {
                self.mensagem =
                    "Clique numa face deste modelo para o contorno paralelo.".to_owned();
                return;
            }
        };
        let Some(alvo_face) = pecas.alvos.face(face) else {
            return;
        };
        let normal = alvo_face.normal;
        let Some(contorno) = contorno_da_face(pecas, face) else {
            self.mensagem = "Esta face não tem um contorno para deslocar.".to_owned();
            return;
        };
        let clique = inferencia::ponto_objeto_de_mundo(&pecas.transformacao, ponto_do_acerto);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.offset.pegada = Some(PegadaOffset {
                face,
                normal,
                clique,
                pixel_do_clique: pos,
                contorno,
                ultima_do_cursor: 0.0,
            });
            e.offset.sob_cursor = None;
            e.offset.alvos = Some(Arc::clone(&pecas.alvos));
            e.offset.recusado = false;
            e.offset.gravado = false;
        }
        self.mensagem.clear();
        self.atualizar_previa_do_offset();
    }

    /// Grava o contorno paralelo de `metros` (com sinal, positivo para dentro) na face pega, num passo "Contorno
    /// paralelo". Recusado, a face e a caixa ficam e a mensagem diz por quê. Gravado, nada fica escolhido e a
    /// ferramenta segue ativa.
    fn gravar_offset(&mut self, metros: f64) -> bool {
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        let Some(face) = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.offset.pegada.as_ref())
            .map(|p| p.face)
        else {
            return false;
        };
        let resultado = self.gravar_acao_livre(objeto, NOME_DO_PASSO_OFFSET, |m| {
            desenho::contorno_paralelo(m, face, metros, Some(PRAZO_DA_ACAO)).map(|d| {
                let mudou = d.mudou;
                (d, mudou)
            })
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                // Só a medida que não cabe pede uma distância menor: a pequena demais, o grupo bloqueado e o teto do
                // arquivo têm a própria frase, e o convite as contradiria (item 6).
                let nao_cabe = e_nao_cabe(&self.mensagem);
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.offset.recusado = nao_cabe;
                }
                false
            }
            Ok(None) => {
                self.mensagem = "Esse contorno já existe: nada mudou.".to_owned();
                false
            }
            Ok(Some(_)) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.offset = EstadoDoOffset {
                        gravado: true,
                        ..EstadoDoOffset::default()
                    };
                    e.caixa.limpar();
                    e.desenho = Default::default();
                    e.escolhidos.clear();
                }
                self.mensagem = format!(
                    "Contorno a {} mm {}.",
                    numero_da_distancia_mm(metros),
                    lado_do_offset(metros)
                );
                true
            }
        }
    }

    /// Enter com Offset: a medida digitada põe a distância (positiva no sentido do cursor, negativa no contrário). Sem
    /// medida, vale como o clique. Sem face pega, avisa.
    pub(crate) fn enter_offset(&mut self) {
        self.garantir_captura();
        self.esquecer_o_gravado_offset();
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(pegada) = e.offset.pegada.clone() else {
            self.mensagem = "Clique na face antes de digitar a distância.".to_owned();
            return;
        };
        if e.caixa.vazia() {
            let (Some(pos), captura) = (e.cursor, e.captura) else {
                self.mensagem = "Mova o cursor para indicar a distância.".to_owned();
                return;
            };
            self.clicar_offset_com(pos, captura);
            return;
        }
        let valor = match e.caixa.valor_com_sinal_mm() {
            Ok(v) => v,
            Err(erro) => {
                self.mensagem = erro.to_string();
                return;
            }
        };
        self.gravar_offset(sentido_do_offset(&pegada) * valor / 1000.0);
    }

    /// A prévia e o rodapé do Offset: o cursor atualiza a última distância; a medida digitada, se há e se lê, manda. A
    /// prévia é `pontos_do_contorno_paralelo_de`, a mesma conta da gravação. Recusada (não cabe), a prévia some e o
    /// rodapé diz a frase da recusa.
    pub(crate) fn atualizar_previa_do_offset(&mut self) {
        let Some(pegada) = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.offset.pegada.clone())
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
        let cru = match cursor {
            Some(pos) => medida_do_cursor(&pecas, &pegada, captura.as_ref(), pos),
            None => None,
        };
        let nao_mede = cursor.is_some() && cru.is_none();
        if let Some(m) = cru {
            pegada.ultima_do_cursor = m;
        }
        let do_cursor = cru.unwrap_or(pegada.ultima_do_cursor);
        let mut ilegivel = false;
        let metros = if caixa.vazia() {
            do_cursor
        } else {
            match caixa.valor_com_sinal_mm() {
                Ok(mm) => sentido_do_offset(&pegada) * mm / 1000.0,
                Err(_) => {
                    ilegivel = true;
                    do_cursor
                }
            }
        };
        let resultado = desenho::pontos_do_contorno_paralelo_de(&pegada.contorno, metros);
        let previa = match &resultado {
            Ok(pontos) => linhas_do_contorno(&pecas, pontos),
            Err(_) => Vec::new(),
        };
        let medidas = if ilegivel {
            "Medida não entendida.".to_owned()
        } else if let Err(erro) = &resultado {
            erro.to_string()
        } else if nao_mede && caixa.vazia() && metros.abs() < 1e-12 {
            MENSAGEM_NAO_MEDE.to_owned()
        } else {
            texto_da_distancia_offset(metros)
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            e.offset.pegada = Some(pegada);
            e.desenho.previa = previa;
            e.desenho.medidas = Some(medidas);
        }
    }

    /// O texto do rodapé no Offset: sem face, o passo; com ela, a distância corrente e o que fazer.
    pub(crate) fn texto_do_passo_do_offset(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return String::new();
        };
        // Com a medida corrente que não cabe, não há o que gravar: o convite é o mesmo antes e depois do Enter (item 6).
        let nao_cabe = e.desenho.medidas.as_deref().is_some_and(e_nao_cabe);
        let proximo = if e.offset.recusado || nao_cabe {
            "Escolha uma distância menor."
        } else {
            "Clique para gravar, ou digite a distância e tecle Enter. Esc cancela."
        };
        match (e.offset.pegada.is_some(), e.desenho.medidas.as_deref()) {
            (false, _) => "Clique na face do contorno. Esc sai.".to_owned(),
            (true, Some(MENSAGEM_NAO_MEDE)) => MENSAGEM_NAO_MEDE.to_owned(),
            // A mesma frase já é a mensagem da recusa (o status junta mensagem e passo): não se repete.
            (true, Some(medidas))
                if self.mensagem.trim_end_matches('.') == medidas.trim_end_matches('.') =>
            {
                proximo.to_owned()
            }
            (true, Some(medidas)) => {
                let ponto = if medidas.ends_with('.') { "" } else { "." };
                format!("{medidas}{ponto} {proximo}")
            }
            (true, None) => proximo.to_owned(),
        }
    }

    /// Um clique ou Enter novo: o que ele disser já não é o "Contorno a ..." da gravação anterior.
    fn esquecer_o_gravado_offset(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.offset.gravado = false;
        }
    }
}

#[cfg(test)]
mod testes {
    //! As provas do Offset pela sessão (2C, parte D): a caixa de 600 x 560 x 720 mm, com o clique, o cursor e a medida
    //! digitada, como o programa faz. Os números saem da conta à mão no comentário de cada teste.
    use std::collections::BTreeMap;

    use modelo::{Id, ObjetoLivre};
    use modelo_livre::{AlvosLivres, DVec3, de_geometria};

    use crate::{Ferramenta, Modificadores, Sessao};

    const VOLUME_DA_CAIXA: f64 = 0.6 * 0.56 * 0.72;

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

    /// O pixel de um ponto do objeto (mm locais), com a câmera atual.
    fn pixel_do_objeto(s: &mut Sessao, id: Id<ObjetoLivre>, local_mm: [f64; 3]) -> (f64, f64) {
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let p = vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar(local_mm);
        let (w, h) = s.viewport();
        let m = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
        (x, y)
    }

    /// O cursor vai ao pixel e clica (o movimento antes do clique, como no programa).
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

    /// Volume e se a malha fecha (cada aresta de triângulo sai num sentido e volta no outro).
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

    #[test]
    fn clique_no_topo_pega_a_face_e_o_rodape_pede_a_distancia() {
        // D2: o primeiro clique pega a face de cima (a face do topo tem normal para cima) e o rodapé pede o clique de
        // novo ou a distância.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        assert_eq!(s.ferramenta(), Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let e = s.edicao_livre.as_ref().expect("modo");
        let pegada = e.offset.pegada.as_ref().expect("face pega");
        assert!(pegada.normal.z > 0.99);
        assert_eq!(pegada.contorno.len(), 4);
        assert!(s.status().contains("Clique para gravar"), "{}", s.status());
    }

    #[test]
    fn cursor_a_50_mm_da_borda_mede_50_para_dentro_e_fora_do_contorno() {
        // A caixa 600 x 560: o ponto (50; 280) no topo está a 50 mm da lateral x = 0, e a mais de 50 mm de qualquer
        // outro lado. A distância é 50 mm para dentro. O ponto (-50; 280) está fora, a 50 mm: 50 mm para fora.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let dentro = pixel_do_objeto(&mut s, id, [50.0, 280.0, 720.0]);
        s.fita_mover(dentro.0, dentro.1);
        assert!(
            s.status().contains("Distância: 50 mm para dentro"),
            "{}",
            s.status()
        );
        let fora = pixel_do_objeto(&mut s, id, [-50.0, 280.0, 720.0]);
        s.fita_mover(fora.0, fora.1);
        assert!(
            s.status().contains("Distância: 50 mm para fora"),
            "{}",
            s.status()
        );
    }

    #[test]
    fn digitar_50_e_enter_grava_o_contorno_para_dentro_sem_mudar_o_volume() {
        // D2 e D3: 50 digitado (sem movimento, para dentro) grava o contorno de 500 x 460 mm no topo. A caixa segue
        // fechada e com o mesmo volume (0,6 x 0,56 x 0,72 m³): o contorno não cria volume.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("50");
        s.enter_do_rodape();
        // A faixa junta a mensagem e o passo: o passo é o convite para continuar.
        assert_eq!(
            s.status(),
            "Contorno a 50 mm para dentro. Clique na face do contorno. Esc sai."
        );
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_DA_CAIXA), "volume {volume}");
    }

    #[test]
    fn distancia_que_nao_cabe_e_recusada_e_o_modelo_fica() {
        // 400 mm para dentro não cabe: a metade da menor largura, 280 mm, é o limite. A frase de recusa sai, a face
        // fica pega, e a geometria segue igual.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let antes = alvos_do(&s, id).faces.len();
        s.fita_definir_texto("400");
        s.enter_do_rodape();
        assert!(
            s.status()
                .contains("Essa distância não cabe neste contorno."),
            "{}",
            s.status()
        );
        assert_eq!(alvos_do(&s, id).faces.len(), antes);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.offset.pegada.is_some())
        );
    }

    #[test]
    fn esc_larga_a_face_e_a_ferramenta_segue() {
        // C7 do Puxar, no Offset: o Esc tira a face pega, e a ferramenta continua.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.esc_na_edicao_livre();
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.offset.pegada.is_none())
        );
        assert_eq!(s.ferramenta(), Ferramenta::Offset);
    }

    #[test]
    fn previa_tem_as_quatro_arestas_do_contorno_novo() {
        // C5 / D2: a prévia de um retângulo 600 x 560 é o contorno de 4 lados, com a cor da prévia.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("50");
        assert_eq!(s.previa_do_desenho_livre().len(), 4);
    }
    #[test]
    fn zona_morta_do_clique_da_zero_e_nao_escolhe_lado() {
        // D2 (item 3 do contrato): com o cursor a menos de 4 px do clique, a distância é zero e não há lado. O número
        // digitado vai então pelo sinal: -50 vai para fora, 50 para dentro.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_mover(topo.0 + 2.0, topo.1);
        assert!(s.status().contains("Distância: 0 mm"), "{}", s.status());
        s.fita_definir_texto("-50");
        s.enter_do_rodape();
        assert!(
            s.status().starts_with("Contorno a 50 mm para fora."),
            "{}",
            s.status()
        );
    }
    #[test]
    fn com_o_cursor_fora_o_digitado_positivo_vai_para_fora() {
        // D2 (item 3): com o cursor já fora do contorno, o positivo segue o lado do cursor (para fora), e o negativo o
        // contrário. Cursor a 50 mm fora da lateral x = 0, número 50: 50 mm para fora.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let fora = pixel_do_objeto(&mut s, id, [-50.0, 280.0, 720.0]);
        s.fita_mover(fora.0, fora.1);
        s.fita_definir_texto("50");
        s.enter_do_rodape();
        assert!(
            s.status().starts_with("Contorno a 50 mm para fora."),
            "{}",
            s.status()
        );
    }

    // ------------------------------------------------------------------------------------ revisão da parte D

    fn sessao_na_pose(
        projecao: crate::camera::TipoProjecao,
        graus: f64,
        base_mm: f64,
    ) -> (Sessao, Id<ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        s.definir_projecao(projecao);
        let id = s.inserir_modelo_livre().expect("inserir");
        let caixa = modelo_livre::caixa_em_mm([600.0, 560.0, 720.0]).expect("caixa");
        s.gravar_geometria_livre(id, caixa, "Teste")
            .expect("gravar");
        s.posicionar_modelo_livre(id, 0.0, 0.0, base_mm, graus)
            .expect("posicionar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        (s, id)
    }

    fn pega(s: &Sessao) -> bool {
        s.edicao_livre
            .as_ref()
            .is_some_and(|e| e.offset.pegada.is_some())
    }

    /// Clica no meio do topo da caixa com o Offset e confere que a face foi pega.
    fn pegar_o_topo(s: &mut Sessao, id: Id<ObjetoLivre>) -> (f64, f64) {
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(s, id, [300.0, 280.0, 720.0]);
        clicar(s, topo);
        assert!(pega(s), "a face não foi pega: {}", s.status());
        topo
    }

    /// Itens 2 e 7: nas duas projeções, parado, girado 30° e elevado 1 m, o cursor a 60 mm da lateral mede 60, e o clique
    /// grava a face de (600 - 120) x (560 - 120) = 480 x 440 mm sem mudar o volume.
    #[test]
    fn cursor_mede_e_grava_em_perspectiva_e_paralela_parado_girado_e_elevado() {
        use crate::camera::TipoProjecao;
        for projecao in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
            for (graus, base) in [(0.0, 0.0), (30.0, 0.0), (0.0, 1000.0), (30.0, 1000.0)] {
                let quadro = format!("{projecao:?} girado {graus} base {base}");
                let (mut s, id) = sessao_na_pose(projecao, graus, base);
                pegar_o_topo(&mut s, id);
                let alvo = pixel_do_objeto(&mut s, id, [60.0, 280.0, 720.0]);
                clicar(&mut s, alvo);
                assert!(
                    s.status().starts_with("Contorno a 60 mm para dentro."),
                    "{quadro}: {}",
                    s.status()
                );
                let alvos = alvos_do(&s, id);
                let (fecha, volume) = malha_fechada_e_volume(&alvos);
                assert!(
                    fecha && perto(volume, VOLUME_DA_CAIXA),
                    "{quadro}: {volume}"
                );
                let miolo = alvos.faces.iter().any(|f| {
                    let area: f64 = f
                        .triangulos
                        .iter()
                        .map(|t| (t[1] - t[0]).cross(t[2] - t[0]).length() / 2.0)
                        .sum();
                    f.normal.z > 0.99 && perto(area, 0.48 * 0.44)
                });
                assert!(miolo, "{quadro}: sem a face de 480 x 440");
            }
        }
    }

    /// Item 4: com menos de 15° entre o raio e o plano da face, o cursor não mede, a frase é a do Puxar e o clique não
    /// grava; o número digitado segue valendo. Com 20°, mede.
    #[test]
    fn plano_quase_de_perfil_nao_mede_e_o_digitado_segue() {
        use crate::camera::{TipoProjecao, VistaPronta};
        for (elevacao, mede) in [(10.0, false), (14.0, false), (16.0, true), (20.0, true)] {
            let (mut s, id) = sessao_com_caixa();
            s.definir_projecao(TipoProjecao::Paralela);
            s.definir_vista(VistaPronta::Frente);
            s.definir_elevacao_da_camera(elevacao);
            let topo = pegar_o_topo(&mut s, id);
            s.fita_mover(topo.0 + 40.0, topo.1);
            let nao_mede = s.status().contains(super::MENSAGEM_NAO_MEDE);
            assert_eq!(!nao_mede, mede, "{elevacao} graus: {}", s.status());
            if mede {
                continue;
            }
            s.clicar_em(0, topo.0 + 40.0, topo.1, Modificadores::NENHUM);
            assert!(pega(&s), "{elevacao} graus: o clique gravou");
            s.fita_definir_texto("50");
            s.enter_do_rodape();
            assert!(
                s.status().starts_with("Contorno a 50 mm para dentro."),
                "{elevacao} graus: {}",
                s.status()
            );
        }
    }

    /// D2: a medida do cursor sai em mm inteiros. A 50,4 mm da lateral vale 50; a 50,6 vale 51. Os pontos ficam fora do
    /// alcance de qualquer captura de ponta, meio ou aresta.
    #[test]
    fn medida_do_cursor_arredonda_para_um_milimetro() {
        for (x, texto) in [(50.4, "50 mm para dentro"), (50.6, "51 mm para dentro")] {
            let (mut s, id) = sessao_com_caixa();
            pegar_o_topo(&mut s, id);
            let alvo = pixel_do_objeto(&mut s, id, [x, 240.0, 720.0]);
            s.fita_mover(alvo.0, alvo.1);
            assert!(
                s.status().contains(&format!("Distância: {texto}.")),
                "{x}: {}",
                s.status()
            );
        }
    }

    /// D2: a captura exata não se arredonda. Um retângulo no topo com um canto a 133,35 mm da lateral: o cursor nele mede
    /// 133,35, e o clique grava esse número.
    #[test]
    fn captura_de_uma_ponta_no_plano_vale_exata() {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        let caixa = modelo_livre::caixa_em_mm([600.0, 560.0, 720.0]).expect("caixa");
        let (mut m, _) = de_geometria(&caixa).expect("abre");
        let grupo = m.modelo().faces.values().next().and_then(|f| f.group);
        let q = |x: f64, y: f64| DVec3::new(x, y, 0.72);
        modelo_livre::desenho::desenhar_linha(&mut m, grupo, q(0.13335, 0.2), q(0.2, 0.3), None)
            .expect("linha");
        let g = modelo_livre::para_geometria(&m).expect("geometria");
        s.gravar_geometria_livre(id, g, "Teste").expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [400.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        assert!(pega(&s), "{}", s.status());
        let canto = pixel_do_objeto(&mut s, id, [133.35, 200.0, 720.0]);
        clicar(&mut s, canto);
        assert!(
            s.status().starts_with("Contorno a 133,35 mm para dentro."),
            "{}",
            s.status()
        );
    }

    /// Item 1: o arrasto pega a face no aperto, mostra a distância e grava no soltar, para dentro e para fora.
    #[test]
    fn arrasto_grava_para_dentro_e_para_fora() {
        for (x, texto) in [(70.0, "70 mm para dentro"), (-70.0, "70 mm para fora")] {
            let (mut s, id) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Offset);
            let aperto = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
            let solto = pixel_do_objeto(&mut s, id, [x, 280.0, 720.0]);
            s.fita_mover(aperto.0, aperto.1);
            s.desenho_apertar(aperto);
            s.arrastar_puxar((aperto.0 + 1.0, aperto.1), 4.0);
            assert!(!pega(&s), "abaixo do limiar, não pega");
            s.arrastar_puxar(solto, 4.0);
            assert!(pega(&s), "{}", s.status());
            assert!(
                s.status().contains(&format!("Distância: {texto}.")),
                "{}",
                s.status()
            );
            s.soltar_com_desenho(0, aperto, solto, Modificadores::NENHUM, 4.0);
            assert!(
                s.status().starts_with(&format!("Contorno a {texto}.")),
                "{}",
                s.status()
            );
        }
    }

    /// Item 12: orbitar, trocar de ferramenta, desfazer e uma geometria nova largam a face pega e a prévia.
    #[test]
    fn orbitar_trocar_de_ferramenta_desfazer_e_geometria_nova_largam_a_face() {
        for ferramenta in [Ferramenta::Orbitar, Ferramenta::Puxar, Ferramenta::Linha] {
            let (mut s, id) = sessao_com_caixa();
            pegar_o_topo(&mut s, id);
            s.definir_ferramenta(ferramenta);
            assert!(!pega(&s), "{ferramenta:?} não largou a face");
            assert!(s.previa_do_desenho_livre().is_empty(), "{ferramenta:?}");
        }
        let (mut s, id) = sessao_com_caixa();
        pegar_o_topo(&mut s, id);
        s.fita_definir_texto("50");
        s.enter_do_rodape();
        let faces = alvos_do(&s, id).faces.len();
        s.fita_definir_texto("");
        pegar_o_topo(&mut s, id);
        s.desfazer();
        assert!(!pega(&s), "o desfazer não largou a face");
        assert_eq!(alvos_do(&s, id).faces.len() + 1, faces);
        pegar_o_topo(&mut s, id);
        let outra = modelo_livre::caixa_em_mm([400.0, 400.0, 400.0]).expect("caixa");
        s.gravar_geometria_livre(id, outra, "Outra")
            .expect("gravar");
        assert!(!pega(&s), "a geometria nova não largou a face");
    }

    /// Item 6: a recusa por medida pequena demais não pede "uma distância menor", e a de medida que não cabe não convida
    /// a clicar para gravar, nem antes nem depois do Enter.
    #[test]
    fn recusa_nao_traz_convite_contraditorio() {
        for pequena in ["0", "0,005"] {
            let (mut s, id) = sessao_com_caixa();
            pegar_o_topo(&mut s, id);
            s.fita_definir_texto(pequena);
            s.enter_do_rodape();
            assert!(s.status().contains("menor que 0,01 mm"), "{}", s.status());
            assert!(
                !s.status().contains("distância menor."),
                "{pequena}: {}",
                s.status()
            );
        }
        let (mut s, id) = sessao_com_caixa();
        pegar_o_topo(&mut s, id);
        s.fita_definir_texto("400");
        let antes = s.status();
        assert!(antes.contains("não cabe neste contorno"), "{antes}");
        assert!(!antes.contains("Clique para gravar"), "{antes}");
        assert!(antes.contains("Escolha uma distância menor."), "{antes}");
        s.enter_do_rodape();
        assert!(!s.status().contains("Clique para gravar"), "{}", s.status());
        // Movendo o cursor sem o número, volta a distância dele e o convite.
        s.esc_na_edicao_livre();
        let alvo = pixel_do_objeto(&mut s, id, [60.0, 280.0, 720.0]);
        s.fita_mover(alvo.0, alvo.1);
        s.mover_aviso_do_puxar();
        assert!(
            s.status()
                .starts_with("Distância: 60 mm para dentro. Clique para gravar"),
            "{}",
            s.status()
        );
    }

    /// Item 1: fora do modo a ferramenta não entra, e a mensagem diz o que fazer.
    #[test]
    fn fora_do_modo_o_offset_nao_entra() {
        let mut s = Sessao::nova();
        s.definir_ferramenta(Ferramenta::Offset);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert!(
            s.status().contains("para fazer o contorno paralelo"),
            "{}",
            s.status()
        );
    }

    #[test]
    #[ignore = "medida de tempo (C5): rodar em release, com --ignored --nocapture"]
    fn tempo_do_movimento_do_offset_com_20_mil_entidades_e_360_lados() {
        use std::time::Instant;
        let mut s = Sessao::nova();
        s.definir_viewport(1366.0, 768.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        let mut modelo = modelo_livre::casos::caixas_diretas(769);
        modelo_livre::desenho::desenhar_circulo(
            &mut modelo,
            None,
            DVec3::new(-2.0, -2.0, 0.0),
            DVec3::Z,
            DVec3::X,
            1.0,
            360,
            None,
        )
        .expect("círculo");
        let entidades = modelo_livre::contar_entidades(modelo.modelo());
        let geometria = modelo_livre::para_geometria(&modelo).expect("geometria");
        s.gravar_geometria_livre(id, geometria, "Teste")
            .expect("gravar");
        s.definir_projecao(crate::camera::TipoProjecao::Paralela);
        s.definir_vista(crate::camera::VistaPronta::Topo);
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Offset);
        let topo = pixel_do_objeto(&mut s, id, [-2000.0, -2000.0, 0.0]);
        let t = Instant::now();
        clicar(&mut s, topo);
        println!("OFFSET clique que pega: {:?}", t.elapsed());
        let lados = s
            .edicao_livre
            .as_ref()
            .and_then(|e| e.offset.pegada.as_ref())
            .map(|p| p.contorno.len());
        assert_eq!(lados, Some(360));
        let mut tempos = Vec::new();
        for i in 0..400usize {
            let r = 10.0 + 1.5 * i as f64;
            let a = i as f64;
            let alvo = pixel_do_objeto(
                &mut s,
                id,
                [-2000.0 + r * a.cos(), -2000.0 + r * a.sin(), 0.0],
            );
            let t = Instant::now();
            s.fita_mover(alvo.0, alvo.1);
            tempos.push(t.elapsed());
        }
        tempos.sort();
        println!(
            "OFFSET_TEMPO entidades={entidades} p50={:?} p95={:?} max={:?}",
            tempos[200], tempos[380], tempos[399]
        );
        let t = Instant::now();
        s.fita_definir_texto("50");
        s.enter_do_rodape();
        println!("OFFSET gravar: {:?} {}", t.elapsed(), s.status());
    }
}
