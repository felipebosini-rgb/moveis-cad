//! Geometria do corpo de um elemento: a representação `Body`, a extrusão vertical e o perfil
//! (retângulo ou polilinha fechada).
//!
//! Os pontos saem já no referencial **do produto** (o placement do elemento), em mm. Quem chama
//! confere o que precisa (vertical no mundo, base no piso, retângulo alinhado ao eixo).

use ifc_lite_core::{AttributeValue, DecodedEntity};
use modelo::{COORDENADA_MAXIMA, PontoPlanta, poligono_simples};

use super::contexto::Contexto;
use super::furo::Malha;
use super::geom::{
    TOLERANCIA_ANGULAR, TOLERANCIA_MM, Transformacao, e_vertical_unitario, proximo, unitario,
};
use super::tipos::MotivoReferencia;
use crate::opcoes::CANTOS_MAXIMOS_DO_FURO;

/// Uma extrusão vertical de um perfil, no referencial do produto.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Extrusao {
    /// Pontos do perfil (plano horizontal do produto), em mm. Fechado: o último não repete o
    /// primeiro.
    pub pontos: Vec<[f64; 3]>,
    /// Cota (Z local, mm) do plano do perfil.
    pub z: f64,
    /// Profundidade da extrusão, em mm (maior que zero).
    pub profundidade: f64,
    /// `+1` se a extrusão sobe a partir do plano do perfil, `-1` se desce.
    pub sentido: f64,
    /// Direção da extrusão no sistema local do produto (unitária).
    pub direcao: [f64; 3],
    /// Normal do plano do perfil no sistema local do produto.
    pub normal_do_perfil: [f64; 3],
}

impl Extrusao {
    /// Cota (Z local) do topo da extrusão.
    pub(super) fn z_topo(&self) -> f64 {
        self.z + self.sentido * self.profundidade
    }
}

/// Um retângulo alinhado aos eixos X e Y do referencial do produto (em mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Retangulo {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

/// Contorno externo e lista de furos internos de um perfil 2D.
pub(super) type PerfilComVazios = (Vec<[f64; 3]>, Vec<Vec<[f64; 3]>>);

impl Contexto<'_> {
    /// Os itens da representação de identificador `identificador` do elemento (`None` se ele não
    /// tem essa representação). Mais de uma representação com esse nome é `VariosItensNoCorpo`.
    pub(super) fn itens_da_representacao(
        &mut self,
        produto: &DecodedEntity,
        identificador: &str,
    ) -> Result<Option<Vec<u32>>, MotivoReferencia> {
        let Some(definicao) = produto.get_ref(6) else {
            return Ok(None);
        };
        let Some(forma) = self.decodificar(definicao) else {
            return Ok(None);
        };
        let mut achados: Vec<Vec<u32>> = Vec::new();
        for rep_id in forma.get_refs(2).unwrap_or_default() {
            let Some(rep) = self.decodificar(rep_id) else {
                continue;
            };
            let nome = rep.get_string(1).unwrap_or("");
            if nome.eq_ignore_ascii_case(identificador) {
                achados.push(rep.get_refs(3).unwrap_or_default());
            }
        }
        match achados.len() {
            0 => Ok(None),
            1 => Ok(achados.pop()),
            _ => Err(MotivoReferencia::VariosItensNoCorpo),
        }
    }

    /// O único item do corpo (`Body`) do elemento. Sem corpo ou com mais de um item: motivo.
    pub(super) fn item_do_corpo(
        &mut self,
        produto: &DecodedEntity,
    ) -> Result<u32, MotivoReferencia> {
        match self.itens_da_representacao(produto, "Body")? {
            Some(itens) if itens.len() == 1 => Ok(itens[0]),
            Some(itens) if itens.len() > 1 => Err(MotivoReferencia::VariosItensNoCorpo),
            _ => Err(MotivoReferencia::SemRepresentacaoDeCorpo),
        }
    }

    /// Lê um item do corpo como extrusão vertical (parede). Direção ou plano do perfil inclinados
    /// viram motivo.
    pub(super) fn extrusao(&mut self, item: u32) -> Result<Extrusao, MotivoReferencia> {
        let e = self.extrusao_livre(item)?;
        if !e_vertical_unitario(e.direcao) {
            return Err(MotivoReferencia::ExtrusaoInclinada);
        }
        if !e_vertical_unitario(e.normal_do_perfil) {
            return Err(MotivoReferencia::PlanoDoPerfilInclinado);
        }
        Ok(e)
    }

    /// Lê um item do corpo como extrusão, sem exigir direção vertical (um vão pode ser extrudado
    /// ao longo da espessura da parede). Booleano, item mapeado e outras geometrias viram motivo.
    pub(super) fn extrusao_livre(&mut self, item: u32) -> Result<Extrusao, MotivoReferencia> {
        let tipo = self.tipo_de(item).unwrap_or_default();
        match tipo.as_str() {
            "IFCEXTRUDEDAREASOLID" => {}
            "IFCBOOLEANRESULT" | "IFCBOOLEANCLIPPINGRESULT" => {
                return Err(MotivoReferencia::ItemBooleano);
            }
            "IFCMAPPEDITEM" => return Err(MotivoReferencia::ItemMapeado),
            outro => return Err(MotivoReferencia::GeometriaNaoSuportada(outro.to_string())),
        }
        let e = self
            .decodificar(item)
            .ok_or_else(|| MotivoReferencia::GeometriaNaoSuportada(tipo.clone()))?;
        let posicao = match e.get_ref(1) {
            Some(p) => self.eixos_3d(p)?,
            None => Transformacao::IDENTIDADE,
        };
        let dir_id = e.get_ref(2).ok_or_else(|| {
            MotivoReferencia::GeometriaNaoSuportada("extrusão sem direção".into())
        })?;
        let direcao = self
            .direcao(dir_id)
            .and_then(unitario)
            .ok_or(MotivoReferencia::ValorNaoFinito)?;
        let direcao_local = posicao.girar(direcao);
        let profundidade = match e.get_float(3) {
            Some(p) => p * self.mm,
            None => return Err(MotivoReferencia::DimensaoNula),
        };
        if !profundidade.is_finite() {
            return Err(MotivoReferencia::ValorNaoFinito);
        }
        if profundidade <= 0.0 {
            return Err(MotivoReferencia::DimensaoNula);
        }
        if profundidade > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        let perfil_id = e
            .get_ref(0)
            .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado("sem perfil".into()))?;
        let perfil = self.perfil(perfil_id)?;
        Ok(Extrusao {
            pontos: perfil.into_iter().map(|p| posicao.aplicar(p)).collect(),
            z: posicao.t[2],
            profundidade,
            sentido: if direcao_local[2] < 0.0 { -1.0 } else { 1.0 },
            direcao: direcao_local,
            normal_do_perfil: posicao.eixo(2),
        })
    }

    /// Lê um item do corpo como malha de faces (`IfcTriangulatedFaceSet` ou `IfcPolygonalFaceSet`), com os
    /// pontos em mm. O `Closed` do arquivo não é usado: quem precisa da malha fechada confere.
    ///
    /// `restam` são os bytes que ainda se pode ler (ver `BYTES_MAXIMOS_DA_MALHA_DO_FURO`): cada registro
    /// desconta o tamanho dele antes de ser lido, de novo a cada vez que é citado.
    pub(super) fn malha(&self, item: u32, restam: &mut usize) -> Result<Malha, MotivoReferencia> {
        let tipo = self.tipo_de(item).unwrap_or_default();
        let nao_suportada = || MotivoReferencia::GeometriaNaoSuportada(tipo.clone());
        let em_triangulos = match tipo.as_str() {
            "IFCTRIANGULATEDFACESET" => true,
            "IFCPOLYGONALFACESET" => false,
            _ => return Err(nao_suportada()),
        };
        let mut ler = |id: u32| {
            *restam = restam
                .checked_sub(self.tamanho_do_registro(id))
                .ok_or(MotivoReferencia::MalhaDoVaoComFacesDemais)?;
            self.decodificar(id).ok_or_else(nao_suportada)
        };
        let e = ler(item)?;
        // `PnIndex` troca o significado dos índices: a `rvt` não o escreve, e aqui não é lido.
        let indice_trocado = e.get_list(if em_triangulos { 4 } else { 3 });
        if indice_trocado.is_some_and(|l| !l.is_empty()) {
            return Err(nao_suportada());
        }
        // Índices de uma face, a partir de zero.
        let cantos = |v: &AttributeValue| -> Option<Vec<usize>> {
            v.as_list()?
                .iter()
                .map(|i| i.as_ifc_index().map(|i| i as usize))
                .collect()
        };
        let mut faces: Vec<Vec<usize>> = Vec::new();
        let mut total = 0;
        let mut juntar = |face: Option<Vec<usize>>| {
            let face = face.ok_or_else(nao_suportada)?;
            total += face.len();
            if total > CANTOS_MAXIMOS_DO_FURO {
                return Err(MotivoReferencia::MalhaDoVaoComFacesDemais);
            }
            faces.push(face);
            Ok(())
        };
        if em_triangulos {
            for v in e.get_list(3).ok_or_else(nao_suportada)? {
                juntar(cantos(v).filter(|f| f.len() == 3))?;
            }
        } else {
            for id in e.get_refs(2).ok_or_else(nao_suportada)? {
                // A face com furos (`IfcIndexedPolygonalFaceWithVoids`) não é de um vão reto.
                if self.tipo_de(id).as_deref() != Some("IFCINDEXEDPOLYGONALFACE") {
                    return Err(nao_suportada());
                }
                juntar(ler(id)?.get(0).and_then(cantos).filter(|f| f.len() >= 3))?;
            }
        }
        let lista = ler(e.get_ref(0).ok_or_else(nao_suportada)?)?;
        let mut pontos = Vec::new();
        for v in lista.get_list(0).ok_or_else(nao_suportada)? {
            let c: Option<Vec<f64>> = v
                .as_list()
                .and_then(|c| c.iter().map(|x| x.as_float()).collect());
            let Some([x, y, z]) = c.as_deref() else {
                return Err(nao_suportada());
            };
            let p = [x * self.mm, y * self.mm, z * self.mm];
            if !p.iter().all(|v| v.is_finite()) {
                return Err(MotivoReferencia::ValorNaoFinito);
            }
            if p.iter().any(|v| v.abs() > COORDENADA_MAXIMA) {
                return Err(MotivoReferencia::CoordenadaForaDoLimite);
            }
            pontos.push(p);
        }
        // Mais pontos que cantos: sobra ponto que nenhuma face usa.
        if pontos.len() > CANTOS_MAXIMOS_DO_FURO {
            return Err(MotivoReferencia::MalhaDoVaoComFacesDemais);
        }
        if faces.iter().flatten().any(|&i| i >= pontos.len()) {
            return Err(nao_suportada());
        }
        Ok(Malha { pontos, faces })
    }

    /// Pontos de um perfil no plano XY do próprio perfil (z zero), em mm. Retângulo vira quatro
    /// cantos; polilinha fechada vira os pontos sem repetir o primeiro.
    pub(super) fn perfil(&mut self, id: u32) -> Result<Vec<[f64; 3]>, MotivoReferencia> {
        let tipo = self.tipo_de(id).unwrap_or_default();
        let e = self
            .decodificar(id)
            .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(tipo.clone()))?;
        match tipo.as_str() {
            "IFCRECTANGLEPROFILEDEF" => {
                let x = e.get_float(3).ok_or(MotivoReferencia::DimensaoNula)? * self.mm;
                let y = e.get_float(4).ok_or(MotivoReferencia::DimensaoNula)? * self.mm;
                if !(x.is_finite() && y.is_finite()) {
                    return Err(MotivoReferencia::ValorNaoFinito);
                }
                if x <= 0.0 || y <= 0.0 {
                    return Err(MotivoReferencia::DimensaoNula);
                }
                if x > COORDENADA_MAXIMA || y > COORDENADA_MAXIMA {
                    return Err(MotivoReferencia::CoordenadaForaDoLimite);
                }
                let posicao = match e.get_ref(2) {
                    Some(p) => self.eixos_2d(p)?,
                    None => Transformacao::IDENTIDADE,
                };
                let cantos = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                Ok(cantos
                    .iter()
                    .map(|(sx, sy)| posicao.aplicar([sx * x / 2.0, sy * y / 2.0, 0.0]))
                    .collect())
            }
            "IFCARBITRARYCLOSEDPROFILEDEF" => {
                let curva_id = e
                    .get_ref(2)
                    .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(tipo.clone()))?;
                let curva_tipo = self.tipo_de(curva_id).unwrap_or_default();
                if curva_tipo != "IFCPOLYLINE" {
                    return Err(MotivoReferencia::PerfilNaoSuportado(curva_tipo));
                }
                let curva = self
                    .decodificar(curva_id)
                    .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(curva_tipo.clone()))?;
                let ids = curva.get_refs(0).unwrap_or_default();
                if ids.len() > self.opcoes.pontos_maximos_polilinha {
                    return Err(MotivoReferencia::PolilinhaComPontosDemais);
                }
                let mut pontos = Vec::with_capacity(ids.len());
                for p in ids {
                    let ponto = self.ponto_2d(p).ok_or(MotivoReferencia::ValorNaoFinito)?;
                    if ponto.iter().any(|v| v.abs() > COORDENADA_MAXIMA) {
                        return Err(MotivoReferencia::CoordenadaForaDoLimite);
                    }
                    pontos.push([ponto[0], ponto[1], 0.0]);
                }
                if pontos.len() >= 2 && pontos.first() == pontos.last() {
                    pontos.pop();
                }
                Ok(pontos)
            }
            outro => Err(MotivoReferencia::PerfilNaoSuportado(outro.to_string())),
        }
    }

    /// Lê um perfil circular (`IFCCIRCLEPROFILEDEF`), retornando `(centro_2d, raio_mm)`.
    pub(super) fn perfil_circular(&mut self, id: u32) -> Result<([f64; 2], f64), MotivoReferencia> {
        let tipo = self.tipo_de(id).unwrap_or_default();
        if tipo != "IFCCIRCLEPROFILEDEF" {
            return Err(MotivoReferencia::PerfilNaoSuportado(tipo));
        }
        let e = self
            .decodificar(id)
            .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(tipo.clone()))?;
        let raio = e.get_float(3).ok_or(MotivoReferencia::DimensaoNula)? * self.mm;
        if !raio.is_finite() {
            return Err(MotivoReferencia::ValorNaoFinito);
        }
        if raio <= 0.0 {
            return Err(MotivoReferencia::DimensaoNula);
        }
        if raio > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        let posicao = match e.get_ref(2) {
            Some(p) => self.eixos_2d(p)?,
            None => Transformacao::IDENTIDADE,
        };
        Ok(([posicao.t[0], posicao.t[1]], raio))
    }

    /// Lê um perfil retangular (`IFCRECTANGLEPROFILEDEF`) com seu placement 2D e dimensões (x, y) em mm.
    pub(super) fn perfil_retangular(
        &mut self,
        id: u32,
    ) -> Result<(Transformacao, f64, f64), MotivoReferencia> {
        let tipo = self.tipo_de(id).unwrap_or_default();
        if tipo != "IFCRECTANGLEPROFILEDEF" {
            return Err(MotivoReferencia::PerfilNaoSuportado(tipo));
        }
        let e = self
            .decodificar(id)
            .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(tipo.clone()))?;
        let x = e.get_float(3).ok_or(MotivoReferencia::DimensaoNula)? * self.mm;
        let y = e.get_float(4).ok_or(MotivoReferencia::DimensaoNula)? * self.mm;
        if !(x.is_finite() && y.is_finite()) {
            return Err(MotivoReferencia::ValorNaoFinito);
        }
        if x <= 0.0 || y <= 0.0 {
            return Err(MotivoReferencia::DimensaoNula);
        }
        if x > COORDENADA_MAXIMA || y > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        let posicao = match e.get_ref(2) {
            Some(p) => self.eixos_2d(p)?,
            None => Transformacao::IDENTIDADE,
        };
        Ok((posicao, x, y))
    }

    /// Lê os pontos de uma polilinha fechada (`IFCPOLYLINE`) no plano XY (z zero), em mm.
    pub(super) fn polilinha_2d(
        &mut self,
        curva_id: u32,
    ) -> Result<Vec<[f64; 3]>, MotivoReferencia> {
        let curva_tipo = self.tipo_de(curva_id).unwrap_or_default();
        if curva_tipo != "IFCPOLYLINE" {
            return Err(MotivoReferencia::PerfilNaoSuportado(curva_tipo));
        }
        let curva = self
            .decodificar(curva_id)
            .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(curva_tipo.clone()))?;
        let ids = curva.get_refs(0).unwrap_or_default();
        if ids.len() > self.opcoes.pontos_maximos_polilinha {
            return Err(MotivoReferencia::PolilinhaComPontosDemais);
        }
        let mut pontos = Vec::with_capacity(ids.len());
        for p in ids {
            let ponto = self.ponto_2d(p).ok_or(MotivoReferencia::ValorNaoFinito)?;
            if ponto.iter().any(|v| v.abs() > COORDENADA_MAXIMA) {
                return Err(MotivoReferencia::CoordenadaForaDoLimite);
            }
            pontos.push([ponto[0], ponto[1], 0.0]);
        }
        if pontos.len() >= 2 && pontos.first() == pontos.last() {
            pontos.pop();
        }
        Ok(pontos)
    }

    /// Lê um perfil fechado com ou sem vazios (`IFCARBITRARYPROFILEDEFWITHVOIDS`,
    /// `IFCARBITRARYCLOSEDPROFILEDEF` ou `IFCRECTANGLEPROFILEDEF`), retornando `(externo, furos)`.
    pub(super) fn perfil_com_vazios(
        &mut self,
        id: u32,
    ) -> Result<PerfilComVazios, MotivoReferencia> {
        let tipo = self.tipo_de(id).unwrap_or_default();
        if tipo == "IFCARBITRARYPROFILEDEFWITHVOIDS" {
            let e = self
                .decodificar(id)
                .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(tipo.clone()))?;
            let ext_id = e
                .get_ref(2)
                .ok_or_else(|| MotivoReferencia::PerfilNaoSuportado(tipo.clone()))?;
            let externo = self.polilinha_2d(ext_id)?;
            let mut furos = Vec::new();
            for furo_id in e.get_refs(3).unwrap_or_default() {
                furos.push(self.polilinha_2d(furo_id)?);
            }
            Ok((externo, furos))
        } else {
            Ok((self.perfil(id)?, Vec::new()))
        }
    }
}

/// Confere que os pontos formam um retângulo alinhado aos eixos X e Y (no plano horizontal do
/// produto), dentro de 0,1 mm. Motivos: `PerfilNaoRetangular` (em L, triângulo, arco...),
/// `RetanguloGiradoNoPlacement` (é um retângulo, mas gira em relação ao placement), `DimensaoNula`
/// (largura ou altura nula) e `PlanoDoPerfilInclinado` (cotas diferentes).
pub(super) fn retangulo_alinhado(pontos: &[[f64; 3]]) -> Result<Retangulo, MotivoReferencia> {
    if pontos.len() != 4 {
        return Err(MotivoReferencia::PerfilNaoRetangular);
    }
    let z0 = pontos[0][2];
    if !pontos.iter().all(|p| proximo(p[2], z0)) {
        return Err(MotivoReferencia::PlanoDoPerfilInclinado);
    }
    let x0 = pontos.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let x1 = pontos
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let y0 = pontos.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let y1 = pontos
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    if proximo(x0, x1) || proximo(y0, y1) {
        return Err(MotivoReferencia::DimensaoNula);
    }
    // Cada canto da caixa tem que ser ocupado por exatamente um ponto.
    let mut ocupados = [false; 4];
    let mut alinhado = true;
    for p in pontos {
        let cx = if proximo(p[0], x0) {
            0
        } else if proximo(p[0], x1) {
            1
        } else {
            alinhado = false;
            break;
        };
        let cy = if proximo(p[1], y0) {
            0
        } else if proximo(p[1], y1) {
            1
        } else {
            alinhado = false;
            break;
        };
        let canto = cy * 2 + cx;
        if ocupados[canto] {
            alinhado = false;
            break;
        }
        ocupados[canto] = true;
    }
    if alinhado && ocupados.iter().all(|&o| o) {
        return Ok(Retangulo { x0, x1, y0, y1 });
    }
    if e_retangulo_girado(pontos) {
        Err(MotivoReferencia::RetanguloGiradoNoPlacement)
    } else {
        Err(MotivoReferencia::PerfilNaoRetangular)
    }
}

/// Maior ângulo entre uma ponta e a normal das faces, em graus. Acima disso o perfil não é uma
/// parede em meia-esquadria: é uma faixa inclinada, e o retângulo equivalente inventaria a parede.
pub(super) const ANGULO_MAXIMO_DA_PONTA_GRAUS: f64 = 60.0;

/// Perfil de quatro pontos com duas faces horizontais (paralelas ao X do placement) e pontas em
/// ângulo: trapézio ou paralelogramo, que o ArchiCAD grava em meia-esquadria. Devolve o retângulo
/// equivalente: as faces em `y0` e `y1`, e o eixo do ponto médio de uma ponta ao da outra, na linha
/// do meio. `None` se o perfil não é esse caso, ou se não é uma parede desse tipo:
///
/// - as faces são o lado longo: o eixo tem de ser mais comprido que a espessura, e cada face tem
///   de ter pelo menos a espessura de comprimento;
/// - as faces se sobrepõem em X (sem sobreposição, o perfil é uma faixa diagonal);
/// - cada ponta faz no máximo `ANGULO_MAXIMO_DA_PONTA_GRAUS` com a normal das faces;
/// - o contorno não se cruza.
///
/// Horizontal: comprimento acima de 0,1 mm e desvio angular até `TOLERANCIA_ANGULAR`. Exatamente
/// duas arestas horizontais, opostas, são as faces; as outras duas são as pontas.
pub(super) fn retangulo_de_pontas_em_angulo(pontos: &[[f64; 3]]) -> Option<Retangulo> {
    if pontos.len() != 4 {
        return None;
    }
    let z0 = pontos[0][2];
    if !pontos.iter().all(|p| proximo(p[2], z0)) {
        return None;
    }
    // Aresta i: do ponto i ao ponto i+1 (módulo 4).
    let aresta = |i: usize| (pontos[i % 4], pontos[(i + 1) % 4]);
    let horizontal = |i: usize| {
        let (a, b) = aresta(i);
        let dx = (b[0] - a[0]).abs();
        dx > TOLERANCIA_MM && (b[1] - a[1]).abs() <= TOLERANCIA_ANGULAR * dx
    };
    let horizontais: Vec<usize> = (0..4).filter(|&i| horizontal(i)).collect();
    let (a, b) = match horizontais.as_slice() {
        // Com a lista em ordem, duas arestas opostas diferem de 2.
        [a, b] if b - a == 2 => (*a, *b),
        _ => return None,
    };
    let y_face_a = {
        let (p, q) = aresta(a);
        (p[1] + q[1]) / 2.0
    };
    let y_face_b = {
        let (p, q) = aresta(b);
        (p[1] + q[1]) / 2.0
    };
    let meio_ponta = |i: usize| {
        let (p, q) = aresta(i);
        (p[0] + q[0]) / 2.0
    };
    let (m1, m2) = (meio_ponta(a + 1), meio_ponta(a + 3));
    let (x0, x1) = (m1.min(m2), m1.max(m2));
    let (y0, y1) = (y_face_a.min(y_face_b), y_face_a.max(y_face_b));
    let espessura = y1 - y0;
    if espessura <= TOLERANCIA_MM || x1 - x0 <= espessura {
        return None;
    }
    // Intervalo em X de cada face (a aresta `a` e a `b`).
    let intervalo = |i: usize| {
        let (p, q) = aresta(i);
        (p[0].min(q[0]), p[0].max(q[0]))
    };
    let (fa0, fa1) = intervalo(a);
    let (fb0, fb1) = intervalo(b);
    let faces_longas = fa1 - fa0 >= espessura && fb1 - fb0 >= espessura;
    let sobrepoem = fa0.max(fb0) + TOLERANCIA_MM < fa1.min(fb1);
    // Pontas em no máximo 60° com a normal: o deslocamento em X de cada ponta, sobre a espessura,
    // é no máximo tan(60°) = √3.
    let limite_em_x = espessura * ANGULO_MAXIMO_DA_PONTA_GRAUS.to_radians().tan();
    let pontas_inclinadas_ok = [a + 1, a + 3].into_iter().all(|i| {
        let (p, q) = aresta(i);
        (q[0] - p[0]).abs() <= limite_em_x
    });
    if !(faces_longas && sobrepoem && pontas_inclinadas_ok) {
        return None;
    }
    let planta: Vec<PontoPlanta> = pontos
        .iter()
        .map(|p| PontoPlanta::novo(p[0], p[1]))
        .collect();
    if poligono_simples(&planta).is_err() {
        return None;
    }
    Some(Retangulo { x0, x1, y0, y1 })
}

/// Se os quatro pontos formam um retângulo (lados consecutivos perpendiculares, lados opostos
/// iguais), em qualquer rotação.
fn e_retangulo_girado(p: &[[f64; 3]]) -> bool {
    let aresta = |a: [f64; 3], b: [f64; 3]| [b[0] - a[0], b[1] - a[1]];
    let arestas = [
        aresta(p[0], p[1]),
        aresta(p[1], p[2]),
        aresta(p[2], p[3]),
        aresta(p[3], p[0]),
    ];
    let comprimento = |v: [f64; 2]| (v[0] * v[0] + v[1] * v[1]).sqrt();
    let perpendiculares = (0..4).all(|i| {
        let (a, b) = (arestas[i], arestas[(i + 1) % 4]);
        let (la, lb) = (comprimento(a), comprimento(b));
        la > 0.0 && lb > 0.0 && ((a[0] * b[0] + a[1] * b[1]) / (la * lb)).abs() < 1e-6
    });
    let opostos_iguais = (comprimento(arestas[0]) - comprimento(arestas[2])).abs() <= 0.1
        && (comprimento(arestas[1]) - comprimento(arestas[3])).abs() <= 0.1;
    perpendiculares && opostos_iguais
}

/// Os pontos de um contorno no plano do mundo (x, y), em mm, depois de levados pelo placement.
pub(super) fn contorno_no_mundo(pontos: &[[f64; 3]], placement: &Transformacao) -> Vec<[f64; 2]> {
    pontos
        .iter()
        .map(|p| {
            let m = placement.aplicar(*p);
            [m[0], m[1]]
        })
        .collect()
}

/// Cota Z de um ponto local levado ao mundo (o placement é vertical, então a cota do mundo é a
/// do local somada à origem).
pub(super) fn cota_no_mundo(placement: &Transformacao, z_local: f64) -> f64 {
    placement.aplicar([0.0, 0.0, z_local])[2]
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> [f64; 3] {
        [x, y, 0.0]
    }

    #[test]
    fn retangulo_alinhado_aceita_os_quatro_cantos_em_qualquer_ordem() {
        let r = retangulo_alinhado(&[p(0.0, 0.0), p(0.0, 75.0), p(4000.0, 75.0), p(4000.0, 0.0)])
            .unwrap();
        assert_eq!((r.x0, r.x1, r.y0, r.y1), (0.0, 4000.0, 0.0, 75.0));
    }

    #[test]
    fn perfil_em_l_nao_e_retangulo() {
        let l = [
            p(0.0, 0.0),
            p(3000.0, 0.0),
            p(3000.0, 1000.0),
            p(1000.0, 1000.0),
            p(1000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        assert_eq!(
            retangulo_alinhado(&l),
            Err(MotivoReferencia::PerfilNaoRetangular)
        );
    }

    #[test]
    fn retangulo_girado_e_motivo_proprio() {
        let c = 30f64.to_radians();
        let g = |x: f64, y: f64| p(x * c.cos() - y * c.sin(), x * c.sin() + y * c.cos());
        let pontos = [g(0.0, 0.0), g(4000.0, 0.0), g(4000.0, 75.0), g(0.0, 75.0)];
        assert_eq!(
            retangulo_alinhado(&pontos),
            Err(MotivoReferencia::RetanguloGiradoNoPlacement)
        );
    }

    #[test]
    fn largura_nula_e_dimensao_nula() {
        let pontos = [p(0.0, 0.0), p(0.0, 75.0), p(0.0, 75.0), p(0.0, 0.0)];
        assert!(retangulo_alinhado(&pontos).is_err());
    }

    #[test]
    fn trapezio_de_pontas_em_angulo_vira_retangulo_pela_linha_do_meio() {
        // Faces em y = -100 e y = 100; pontas de (0,-100)-(200,100) e de (3000,-100)-(2800,100).
        let t = [
            p(0.0, -100.0),
            p(3000.0, -100.0),
            p(2800.0, 100.0),
            p(200.0, 100.0),
        ];
        let r = retangulo_de_pontas_em_angulo(&t).expect("trapézio");
        // Eixo: do ponto médio da ponta esquerda (100, 0) ao da direita (2900, 0).
        assert_eq!((r.x0, r.x1, r.y0, r.y1), (100.0, 2900.0, -100.0, 100.0));
    }

    #[test]
    fn paralelogramo_entra_pela_mesma_regra() {
        let pl = [
            p(0.0, -100.0),
            p(3000.0, -100.0),
            p(3200.0, 100.0),
            p(200.0, 100.0),
        ];
        let r = retangulo_de_pontas_em_angulo(&pl).expect("paralelogramo");
        assert_eq!((r.x0, r.x1, r.y0, r.y1), (100.0, 3100.0, -100.0, 100.0));
    }

    #[test]
    fn quadrilatero_sem_faces_paralelas_e_recusado() {
        let q = [
            p(0.0, -100.0),
            p(3000.0, -100.0),
            p(2500.0, 200.0),
            p(300.0, 100.0),
        ];
        assert!(retangulo_de_pontas_em_angulo(&q).is_none());
    }

    #[test]
    fn pontas_que_se_cruzam_sao_recusadas() {
        // Duas faces horizontais, mas as pontas se cruzam: o eixo sai de comprimento zero.
        let cruzado = [
            p(0.0, -100.0),
            p(3000.0, -100.0),
            p(0.0, 100.0),
            p(3000.0, 100.0),
        ];
        assert!(retangulo_de_pontas_em_angulo(&cruzado).is_none());
    }

    #[test]
    fn ponta_acima_de_60_graus_e_recusada() {
        // Ponta de (4000,0) a (3000,200): dx 1000 sobre espessura 200, a 79° da normal.
        let faixa = [
            p(0.0, 0.0),
            p(4000.0, 0.0),
            p(3000.0, 200.0),
            p(200.0, 200.0),
        ];
        assert!(retangulo_de_pontas_em_angulo(&faixa).is_none());
    }

    #[test]
    fn ponta_ate_60_graus_e_aceita() {
        // Ponta com dx 340 sobre espessura 200 (até √3·200 ≈ 346): 59,5°.
        let t = [
            p(0.0, 0.0),
            p(4000.0, 0.0),
            p(3660.0, 200.0),
            p(340.0, 200.0),
        ];
        assert!(retangulo_de_pontas_em_angulo(&t).is_some());
    }

    #[test]
    fn faces_sem_sobreposicao_em_x_sao_recusadas() {
        // Faces de 300 mm em X ([0,300] e [310,610]), pontas de 310 mm: nenhuma sobreposição.
        let diagonal = [p(0.0, 0.0), p(300.0, 0.0), p(610.0, 200.0), p(310.0, 200.0)];
        assert!(retangulo_de_pontas_em_angulo(&diagonal).is_none());
    }

    #[test]
    fn retangulo_alinhado_e_trapezio_nao_se_confundem() {
        let r = [p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 200.0), p(0.0, 200.0)];
        // Retângulo alinhado: a rotina de retângulo é quem decide; esta rotina não o reclama.
        assert!(retangulo_alinhado(&r).is_ok());
        let t = [
            p(0.0, -100.0),
            p(3000.0, -100.0),
            p(2800.0, 100.0),
            p(200.0, 100.0),
        ];
        assert!(retangulo_alinhado(&t).is_err());
    }
}
