//! Objetos estruturais: `IfcColumn` -> [`Pilar`], `IfcBeam` -> [`Viga`], `IfcSlab` -> [`Laje`].
//!
//! Os que não cabem no modelo nativo (perfis compostos, vigas inclinadas, geometria booleana ou
//! tesselada, lajes inclinadas) vão para `pendentes_de_referencia` com motivo explícito.

use std::collections::HashMap;

use modelo::MAX_PONTOS_CONTORNO;
use modelo::{
    COORDENADA_MAXIMA, Fase, Id, Laje, MAX_ABERTURAS_POR_LAJE, PerfilPilar, Pilar, PontoPlanta,
    TOLERANCIA_POLIGONO, Uuid, Viga, poligono_contido_em, poligono_simples, poligonos_se_sobrepoem,
};

use super::contexto::{Contexto, Desfecho};
use super::geom::{
    TETO_ALTURA_MM, TETO_ESPESSURA_MM, TOLERANCIA_ANGULAR, TOLERANCIA_MM, Transformacao,
    e_vertical_unitario, produto, unitario,
};
use super::niveis::NivelLido;
use super::paredes::{dentro_do_limite, pontos_planta};
use super::tipos::{AgregadorNativo, MotivoReferencia};
use crate::erro::Erro;

pub(super) const TIPOS_PILAR: &[&str] = &["IFCCOLUMN", "IFCCOLUMNSTANDARDCASE"];
pub(super) const TIPOS_VIGA: &[&str] = &["IFCBEAM", "IFCBEAMSTANDARDCASE"];
pub(super) const TIPOS_LAJE: &[&str] = &["IFCSLAB", "IFCSLABSTANDARDCASE", "IFCSLABELEMENTEDCASE"];

impl Contexto<'_> {
    pub(super) fn ler_pilares(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
    ) -> Result<Vec<(Id<Pilar>, Pilar, bool)>, Erro> {
        let mut saida = Vec::new();
        for &tipo in TIPOS_PILAR {
            for id in self.ids_do_tipo(tipo) {
                self.conferir_tempo()?;
                let Some(e) = self.decodificar(id) else {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR009",
                        None,
                        None,
                        format!("pilar #{id} ilegível: ignorado"),
                    );
                    continue;
                };
                let guid = e.get_string(0).unwrap_or("").to_string();
                let nome = nome_ou_padrao(&e, "Pilar");
                if e.get_ref(6).is_none() {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR011",
                        Some(&guid),
                        Some(&nome),
                        "pilar sem representação: ignorado",
                    );
                    continue;
                }
                let nivel_idx = self.nivel_do_elemento(id, nivel_de);
                match self.ler_pilar_nativo(id, &e, niveis, nivel_idx, &nome) {
                    Ok((pilar, fase_lida)) => {
                        let pilar_id = self.id_novo_ou_do_guid::<Pilar>(id, &guid, Some(&nome));
                        self.contar(tipo, Desfecho::Nativo);
                        saida.push((pilar_id, pilar, fase_lida));
                    }
                    Err(motivo) => {
                        self.contar(tipo, Desfecho::Referencia);
                        self.pendente(id, &guid, tipo, &nome, motivo);
                    }
                }
            }
        }
        Ok(saida)
    }

    pub(super) fn ler_vigas(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
    ) -> Result<Vec<(Id<Viga>, Viga, bool)>, Erro> {
        let mut saida = Vec::new();
        for &tipo in TIPOS_VIGA {
            for id in self.ids_do_tipo(tipo) {
                self.conferir_tempo()?;
                let Some(e) = self.decodificar(id) else {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR009",
                        None,
                        None,
                        format!("viga #{id} ilegível: ignorada"),
                    );
                    continue;
                };
                let guid = e.get_string(0).unwrap_or("").to_string();
                let nome = nome_ou_padrao(&e, "Viga");
                if e.get_ref(6).is_none() {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR011",
                        Some(&guid),
                        Some(&nome),
                        "viga sem representação: ignorada",
                    );
                    continue;
                }
                let nivel_idx = self.nivel_do_elemento(id, nivel_de);
                match self.ler_viga_nativa(id, &e, niveis, nivel_idx, &nome) {
                    Ok((viga, fase_lida)) => {
                        let viga_id = self.id_novo_ou_do_guid::<Viga>(id, &guid, Some(&nome));
                        self.contar(tipo, Desfecho::Nativo);
                        saida.push((viga_id, viga, fase_lida));
                    }
                    Err(motivo) => {
                        self.contar(tipo, Desfecho::Referencia);
                        self.pendente(id, &guid, tipo, &nome, motivo);
                    }
                }
            }
        }
        Ok(saida)
    }

    pub(super) fn ler_lajes(
        &mut self,
        niveis: &[NivelLido],
        nivel_de: &HashMap<u32, usize>,
    ) -> Result<Vec<(Id<Laje>, Laje, bool)>, Erro> {
        let mut saida = Vec::new();
        for &tipo in TIPOS_LAJE {
            for id in self.ids_do_tipo(tipo) {
                self.conferir_tempo()?;
                let Some(e) = self.decodificar(id) else {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR009",
                        None,
                        None,
                        format!("laje #{id} ilegível: ignorada"),
                    );
                    continue;
                };
                let guid = e.get_string(0).unwrap_or("").to_string();
                let nome = nome_ou_padrao(&e, "Laje");
                if e.get_ref(6).is_none() {
                    self.contar(tipo, Desfecho::Ignorado);
                    self.aviso(
                        "IR011",
                        Some(&guid),
                        Some(&nome),
                        "laje sem representação: ignorada",
                    );
                    continue;
                }
                // Cobertura e patamar não são laje estrutural (não viram laje do pavimento), e a leitura
                // nativa deles ainda não existe: vão como malha de referência, com aviso, para a geometria
                // não sumir. Só a ida e volta do próprio Axiordos deixa de pôr a malha: se o projeto já
                // tem a cobertura ou a escada de que a laje é parte, a aplicação não a põe de novo.
                if self.e_cobertura_ou_patamar(id, &e) {
                    self.aviso(
                        "IR027",
                        Some(&guid),
                        Some(&nome),
                        "laje de cobertura ou de patamar: não é laje estrutural; vai como malha de referência (a leitura nativa de cobertura e de escada ainda não existe)",
                    );
                    let agregador = self.agregador_nativo(id);
                    self.contar(tipo, Desfecho::Referencia);
                    self.pendente(
                        id,
                        &guid,
                        tipo,
                        &nome,
                        MotivoReferencia::TipoNaoConvertido(format!(
                            "{tipo} de cobertura ou de patamar"
                        )),
                    );
                    if let Some(pendente) = self.pendentes.last_mut() {
                        pendente.agregador_nativo = agregador;
                    }
                    continue;
                }
                let nivel_idx = self.nivel_do_elemento(id, nivel_de);
                match self.ler_laje_nativa(id, &e, niveis, nivel_idx, &nome) {
                    Ok(LajeLida {
                        laje,
                        aberturas_consumidas,
                        rebaixos,
                        fase_lida,
                    }) => {
                        // Vãos que se sobrepõem: a laje vai para referência (o furo não é sem sentido).
                        if self.aberturas_se_sobrepoem(&laje.aberturas)? {
                            self.contar(tipo, Desfecho::Referencia);
                            self.pendente(
                                id,
                                &guid,
                                tipo,
                                &nome,
                                MotivoReferencia::VaoNaoNativoNaParede,
                            );
                            continue;
                        }
                        let laje_id = self.id_novo_ou_do_guid::<Laje>(id, &guid, Some(&nome));
                        self.contar(tipo, Desfecho::Nativo);
                        for (ab_id, ab_tipo, ab_guid, ab_nome) in rebaixos {
                            // O vão ainda é referência (o hospedeiro é a laje, não uma parede): sai dela.
                            if self.pendentes.iter().any(|p| p.id_express == ab_id) {
                                self.pendentes.retain(|p| p.id_express != ab_id);
                                self.trocar_desfecho(
                                    &ab_tipo,
                                    Desfecho::Referencia,
                                    Desfecho::Ignorado,
                                );
                            }
                            self.aviso(
                                "IR024",
                                Some(&ab_guid),
                                Some(&ab_nome),
                                "abertura que não atravessa a espessura da laje (rebaixo): não vira furo e fica de fora",
                            );
                        }
                        for (ab_id, ab_tipo) in aberturas_consumidas {
                            let era_pendente = self.pendentes.iter().any(|p| p.id_express == ab_id);
                            if era_pendente {
                                self.pendentes.retain(|p| p.id_express != ab_id);
                                self.trocar_desfecho(
                                    &ab_tipo,
                                    Desfecho::Referencia,
                                    Desfecho::Nativo,
                                );
                                self.ja_contados.insert(ab_id);
                            } else if self.ja_contados.insert(ab_id) {
                                self.contar(&ab_tipo, Desfecho::Nativo);
                            }
                        }
                        saida.push((laje_id, laje, fase_lida));
                    }
                    Err(motivo) => {
                        self.contar(tipo, Desfecho::Referencia);
                        self.pendente(id, &guid, tipo, &nome, motivo);
                    }
                }
            }
        }
        Ok(saida)
    }

    /// Algum par de vãos da laje se sobrepõe? Confere o tempo a cada vão.
    fn aberturas_se_sobrepoem(&self, aberturas: &[Vec<PontoPlanta>]) -> Result<bool, Erro> {
        for i in 0..aberturas.len() {
            self.conferir_tempo()?;
            for j in (i + 1)..aberturas.len() {
                if poligonos_se_sobrepoem(&aberturas[i], &aberturas[j]) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Laje de cobertura (`PredefinedType` `.ROOF.`, ou agregada a um `IfcRoof`) ou de patamar
    /// (`.LANDING.`, ou agregada a escada).
    fn e_cobertura_ou_patamar(&self, id: u32, e: &ifc_lite_core::DecodedEntity) -> bool {
        let predefinido = e.get(8).and_then(|v| v.as_enum()).unwrap_or("");
        if predefinido.eq_ignore_ascii_case("ROOF") || predefinido.eq_ignore_ascii_case("LANDING") {
            return true;
        }
        self.relacoes
            .agregado_em
            .get(&id)
            .and_then(|pai| self.tipo_de(*pai))
            .is_some_and(|tipo| matches!(tipo.as_str(), "IFCROOF" | "IFCSTAIR" | "IFCSTAIRFLIGHT"))
    }

    /// O objeto nativo que agrega a laje: o `IfcRoof` (cobertura) ou o `IfcStair` (escada), com o
    /// GlobalId válido. `None` se a laje não é agregada a eles (ver [`AgregadorNativo`]).
    fn agregador_nativo(&self, id: u32) -> Option<AgregadorNativo> {
        let pai = *self.relacoes.agregado_em.get(&id)?;
        let tipo = self.tipo_de(pai)?;
        let entidade = self.decodificar(pai)?;
        let uuid = Uuid::from_bytes(super::guid::bytes_do_guid(entidade.get_string(0)?)?);
        match tipo.as_str() {
            "IFCROOF" => Some(AgregadorNativo::Cobertura(uuid)),
            "IFCSTAIR" => Some(AgregadorNativo::Escada(uuid)),
            _ => None,
        }
    }

    fn ler_extrusao_basica(
        &mut self,
        item: u32,
    ) -> Result<(Transformacao, [f64; 3], f64, u32), MotivoReferencia> {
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
        let profundidade = e.get_float(3).ok_or(MotivoReferencia::DimensaoNula)? * self.mm;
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
        Ok((posicao, direcao, profundidade, perfil_id))
    }

    fn ler_pilar_nativo(
        &mut self,
        id: u32,
        e: &ifc_lite_core::DecodedEntity,
        niveis: &[NivelLido],
        nivel_idx: Option<usize>,
        nome: &str,
    ) -> Result<(Pilar, bool), MotivoReferencia> {
        let nivel_idx = nivel_idx.ok_or(MotivoReferencia::SemPavimento)?;
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let placement = self.placement_do_mundo(placement_id)?;
        if !placement.e_vertical() {
            return Err(MotivoReferencia::PlacementInclinado);
        }
        let item = self.item_do_corpo(e)?;
        let (posicao, direcao, profundidade, perfil_id) = self.ler_extrusao_basica(item)?;
        let t_mundo = placement.compor(&posicao);
        let dir_mundo = t_mundo.girar(direcao);
        if !e_vertical_unitario(dir_mundo) {
            return Err(MotivoReferencia::ExtrusaoInclinada);
        }
        if !e_vertical_unitario(t_mundo.eixo(2)) {
            return Err(MotivoReferencia::PlanoDoPerfilInclinado);
        }
        if profundidade > TETO_ALTURA_MM {
            return Err(MotivoReferencia::MedidaAcimaDoTeto);
        }

        let perfil_tipo = self.tipo_de(perfil_id).unwrap_or_default();
        let perfil = match perfil_tipo.as_str() {
            "IFCCIRCLEPROFILEDEF" => {
                let (centro_2d, raio) = self.perfil_circular(perfil_id)?;
                if raio > TETO_ESPESSURA_MM {
                    return Err(MotivoReferencia::MedidaAcimaDoTeto);
                }
                let c = t_mundo.aplicar([centro_2d[0], centro_2d[1], 0.0]);
                let centro = PontoPlanta::novo(c[0], c[1]);
                checar_limite(&[centro])?;
                PerfilPilar::Circular { centro, raio }
            }
            "IFCRECTANGLEPROFILEDEF" => {
                let (pos_2d, largura, profundidade_sec) = self.perfil_retangular(perfil_id)?;
                if largura > TETO_ESPESSURA_MM || profundidade_sec > TETO_ESPESSURA_MM {
                    return Err(MotivoReferencia::MedidaAcimaDoTeto);
                }
                let c = t_mundo.aplicar([pos_2d.t[0], pos_2d.t[1], 0.0]);
                let centro = PontoPlanta::novo(c[0], c[1]);
                checar_limite(&[centro])?;
                let eixo_x = t_mundo.girar(pos_2d.eixo(0));
                let angulo_graus = normalizar_angulo(eixo_x[1].atan2(eixo_x[0]).to_degrees());
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade: profundidade_sec,
                    angulo_graus,
                }
            }
            "IFCARBITRARYCLOSEDPROFILEDEF" => {
                let pts_3d = self.perfil(perfil_id)?;
                let pts_mundo: Vec<PontoPlanta> = pts_3d
                    .into_iter()
                    .map(|p| {
                        let m = t_mundo.aplicar(p);
                        PontoPlanta::novo(m[0], m[1])
                    })
                    .collect();
                checar_limite(&pts_mundo)?;
                let (centro, largura, profundidade_sec, angulo_graus) =
                    retangulo_orientado(&pts_mundo)?;
                if largura > TETO_ESPESSURA_MM || profundidade_sec > TETO_ESPESSURA_MM {
                    return Err(MotivoReferencia::MedidaAcimaDoTeto);
                }
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade: profundidade_sec,
                    angulo_graus,
                }
            }
            _ => return Err(MotivoReferencia::PerfilNaoSuportado(perfil_tipo)),
        };

        let z0 = t_mundo.t[2];
        let z1 = z0 + dir_mundo[2] * profundidade;
        let elevacao_base = z0.min(z1) - niveis[nivel_idx].nivel.elevacao;
        if !elevacao_base.is_finite() || elevacao_base.abs() > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }

        let fase_lida = self.fase_do_elemento(id);
        Ok((
            Pilar {
                nome: nome.to_string(),
                nivel: niveis[nivel_idx].id,
                ambiente: None,
                material: None,
                perfil,
                altura: profundidade,
                elevacao_base,
                fase: fase_lida.unwrap_or(Fase::Existente),
                etiquetas: Vec::new(),
            },
            fase_lida.is_some(),
        ))
    }

    fn ler_viga_nativa(
        &mut self,
        id: u32,
        e: &ifc_lite_core::DecodedEntity,
        niveis: &[NivelLido],
        nivel_idx: Option<usize>,
        nome: &str,
    ) -> Result<(Viga, bool), MotivoReferencia> {
        let nivel_idx = nivel_idx.ok_or(MotivoReferencia::SemPavimento)?;
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let placement = self.placement_do_mundo(placement_id)?;
        let item = self.item_do_corpo(e)?;
        let (posicao, direcao, profundidade, perfil_id) = self.ler_extrusao_basica(item)?;
        let t_mundo = placement.compor(&posicao);
        let dir_mundo = t_mundo.girar(direcao);

        let perfil_tipo = self.tipo_de(perfil_id).unwrap_or_default();

        // Caso A: extrusão horizontal ao longo do eixo da viga (padrão IFC para IfcBeam).
        if dir_mundo[2].abs() <= TOLERANCIA_ANGULAR {
            let (pos_2d, dx, dy) = match perfil_tipo.as_str() {
                "IFCRECTANGLEPROFILEDEF" => self.perfil_retangular(perfil_id)?,
                _ => return Err(MotivoReferencia::PerfilNaoSuportado(perfil_tipo)),
            };
            let ux = t_mundo.girar(pos_2d.eixo(0));
            let uy = t_mundo.girar(pos_2d.eixo(1));
            let (largura, altura) = if e_vertical_unitario(ux) && uy[2].abs() <= TOLERANCIA_ANGULAR
            {
                (dy, dx)
            } else if e_vertical_unitario(uy) && ux[2].abs() <= TOLERANCIA_ANGULAR {
                (dx, dy)
            } else {
                return Err(MotivoReferencia::PlanoDoPerfilInclinado);
            };
            if largura > TETO_ESPESSURA_MM || altura > TETO_ESPESSURA_MM {
                return Err(MotivoReferencia::MedidaAcimaDoTeto);
            }
            let c = t_mundo.aplicar([pos_2d.t[0], pos_2d.t[1], 0.0]);
            let inicio = PontoPlanta::novo(c[0], c[1]);
            let fim = PontoPlanta::novo(
                c[0] + dir_mundo[0] * profundidade,
                c[1] + dir_mundo[1] * profundidade,
            );
            checar_limite(&[inicio, fim])?;
            if (fim.x - inicio.x).hypot(fim.y - inicio.y) <= TOLERANCIA_POLIGONO {
                return Err(MotivoReferencia::DimensaoNula);
            }
            let elevacao_base = c[2] - altura * 0.5 - niveis[nivel_idx].nivel.elevacao;
            if !elevacao_base.is_finite() || elevacao_base.abs() > COORDENADA_MAXIMA {
                return Err(MotivoReferencia::CoordenadaForaDoLimite);
            }
            let fase_lida = self.fase_do_elemento(id);
            return Ok((
                Viga {
                    nome: nome.to_string(),
                    nivel: niveis[nivel_idx].id,
                    ambiente: None,
                    material: None,
                    inicio,
                    fim,
                    largura,
                    altura,
                    elevacao_base,
                    fase: fase_lida.unwrap_or(Fase::Existente),
                    etiquetas: Vec::new(),
                },
                fase_lida.is_some(),
            ));
        }

        // Caso B: extrusão vertical de um retângulo em planta.
        if !e_vertical_unitario(dir_mundo) {
            return Err(MotivoReferencia::ExtrusaoInclinada);
        }
        if !e_vertical_unitario(t_mundo.eixo(2)) {
            return Err(MotivoReferencia::PlanoDoPerfilInclinado);
        }
        let (pos_2d, dx, dy) = match perfil_tipo.as_str() {
            "IFCRECTANGLEPROFILEDEF" => self.perfil_retangular(perfil_id)?,
            _ => return Err(MotivoReferencia::PerfilNaoSuportado(perfil_tipo)),
        };
        if profundidade > TETO_ESPESSURA_MM || dx.min(dy) > TETO_ESPESSURA_MM {
            return Err(MotivoReferencia::MedidaAcimaDoTeto);
        }
        let c = t_mundo.aplicar([pos_2d.t[0], pos_2d.t[1], 0.0]);
        let (eixo_dir, comp, largura) = if dx >= dy {
            (t_mundo.girar(pos_2d.eixo(0)), dx, dy)
        } else {
            (t_mundo.girar(pos_2d.eixo(1)), dy, dx)
        };
        let metade = comp * 0.5;
        let inicio = PontoPlanta::novo(c[0] - eixo_dir[0] * metade, c[1] - eixo_dir[1] * metade);
        let fim = PontoPlanta::novo(c[0] + eixo_dir[0] * metade, c[1] + eixo_dir[1] * metade);
        checar_limite(&[inicio, fim])?;
        if (fim.x - inicio.x).hypot(fim.y - inicio.y) <= TOLERANCIA_POLIGONO {
            return Err(MotivoReferencia::DimensaoNula);
        }
        let z0 = t_mundo.t[2];
        let z1 = z0 + dir_mundo[2] * profundidade;
        let elevacao_base = z0.min(z1) - niveis[nivel_idx].nivel.elevacao;
        if !elevacao_base.is_finite() || elevacao_base.abs() > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }

        let fase_lida = self.fase_do_elemento(id);
        Ok((
            Viga {
                nome: nome.to_string(),
                nivel: niveis[nivel_idx].id,
                ambiente: None,
                material: None,
                inicio,
                fim,
                largura,
                altura: profundidade,
                elevacao_base,
                fase: fase_lida.unwrap_or(Fase::Existente),
                etiquetas: Vec::new(),
            },
            fase_lida.is_some(),
        ))
    }

    fn ler_laje_nativa(
        &mut self,
        id: u32,
        e: &ifc_lite_core::DecodedEntity,
        niveis: &[NivelLido],
        nivel_idx: Option<usize>,
        nome: &str,
    ) -> Result<LajeLida, MotivoReferencia> {
        let nivel_idx = nivel_idx.ok_or(MotivoReferencia::SemPavimento)?;
        let placement_id = e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente)?;
        let placement = self.placement_do_mundo(placement_id)?;
        if !placement.e_vertical() {
            return Err(MotivoReferencia::PlacementInclinado);
        }
        let item = self.item_do_corpo(e)?;
        let (posicao, direcao, profundidade, perfil_id) = self.ler_extrusao_basica(item)?;
        let t_mundo = placement.compor(&posicao);
        let dir_mundo = t_mundo.girar(direcao);
        if !e_vertical_unitario(dir_mundo) {
            return Err(MotivoReferencia::ExtrusaoInclinada);
        }
        if !e_vertical_unitario(t_mundo.eixo(2)) {
            return Err(MotivoReferencia::PlanoDoPerfilInclinado);
        }
        if profundidade > TETO_ESPESSURA_MM {
            return Err(MotivoReferencia::MedidaAcimaDoTeto);
        }

        let z0 = t_mundo.t[2];
        let z1 = z0 + dir_mundo[2] * profundidade;
        let laje_z_min = z0.min(z1);
        let laje_z_max = z0.max(z1);

        let (ext_3d, furos_3d) = self.perfil_com_vazios(perfil_id)?;
        // Teto antes de qualquer conta com os vãos: o número deles e os pontos somados (a conta de
        // contenção e a de sobreposição crescem com o produto dos pontos).
        let quantos_vaos_do_arquivo = self
            .relacoes
            .aberturas_da_parede
            .get(&id)
            .map_or(0, Vec::len);
        if furos_3d.len() + quantos_vaos_do_arquivo > MAX_ABERTURAS_POR_LAJE {
            return Err(MotivoReferencia::AberturasDemaisNaLaje);
        }
        let mut pontos_nos_vaos: usize = furos_3d.iter().map(Vec::len).sum();
        if pontos_nos_vaos > MAX_PONTOS_CONTORNO {
            return Err(MotivoReferencia::AberturasDemaisNaLaje);
        }
        let contorno = para_planta_verificado(&ext_3d, &t_mundo)?;
        let mut aberturas = Vec::with_capacity(furos_3d.len());
        for furo in furos_3d {
            let ab_pts = para_planta_verificado(&furo, &t_mundo)?;
            if !poligono_contido_em(&ab_pts, &contorno) {
                return Err(MotivoReferencia::VaoNaoNativoNaParede);
            }
            aberturas.push(ab_pts);
        }

        // Se a laje tiver vãos em `IfcRelVoidsElement`, só aceita se forem extrusões verticais simples
        // contidas no contorno e atravessando a espessura da laje.
        let mut aberturas_consumidas = Vec::new();
        let mut rebaixos = Vec::new();
        if let Some(ab_ids) = self.relacoes.aberturas_da_parede.get(&id).cloned() {
            for ab_id in ab_ids {
                if self
                    .relacoes
                    .vaos_citados_por_mais_de_uma_parede
                    .contains(&ab_id)
                {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                }
                let ab_tipo = self.tipo_de(ab_id).unwrap_or_default();
                let Some(ab_e) = self.decodificar(ab_id) else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                let Ok(ab_pl_id) = ab_e.get_ref(5).ok_or(MotivoReferencia::PlacementAusente) else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                let Ok(ab_pl) = self.placement_do_mundo(ab_pl_id) else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                if !ab_pl.e_vertical() {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                }
                let Ok(ab_item) = self.item_do_corpo(&ab_e) else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                let Ok((ab_pos, ab_dir, ab_prof, ab_perfil_id)) = self.ler_extrusao_basica(ab_item)
                else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                let ab_t = ab_pl.compor(&ab_pos);
                let ab_dir_mundo = ab_t.girar(ab_dir);
                if !e_vertical_unitario(ab_dir_mundo) || !e_vertical_unitario(ab_t.eixo(2)) {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                }
                let ab_z0 = ab_t.t[2];
                let ab_z1 = ab_z0 + ab_dir_mundo[2] * ab_prof;
                let (ab_z_min, ab_z_max) = (ab_z0.min(ab_z1), ab_z0.max(ab_z1));
                if ab_z_max <= laje_z_min + TOLERANCIA_MM || ab_z_min >= laje_z_max - TOLERANCIA_MM
                {
                    // Não cruza a laje: não é vão dela.
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                }
                if ab_z_min > laje_z_min + TOLERANCIA_MM || ab_z_max < laje_z_max - TOLERANCIA_MM {
                    // Cruza só parte da espessura (rebaixo, `.RECESS.` ou um vão que para no meio):
                    // não é furo passante. Fica de fora, com aviso IR024 (ver `ler_lajes`).
                    let guid = ab_e.get_string(0).unwrap_or("").to_string();
                    let nome = ab_e.get_string(2).unwrap_or("").to_string();
                    rebaixos.push((ab_id, ab_tipo, guid, nome));
                    continue;
                }
                let Ok(ab_pts_3d) = self.perfil(ab_perfil_id) else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                let Ok(ab_pts) = para_planta_verificado(&ab_pts_3d, &ab_t) else {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                };
                pontos_nos_vaos += ab_pts.len();
                if pontos_nos_vaos > MAX_PONTOS_CONTORNO {
                    return Err(MotivoReferencia::AberturasDemaisNaLaje);
                }
                if !poligono_contido_em(&ab_pts, &contorno) {
                    return Err(MotivoReferencia::VaoNaoNativoNaParede);
                }
                aberturas.push(ab_pts);
                aberturas_consumidas.push((ab_id, ab_tipo));
            }
        }

        let elevacao_topo = laje_z_max - niveis[nivel_idx].nivel.elevacao;
        if !elevacao_topo.is_finite() || elevacao_topo.abs() > COORDENADA_MAXIMA {
            return Err(MotivoReferencia::CoordenadaForaDoLimite);
        }
        let fase_lida = self.fase_do_elemento(id);
        Ok(LajeLida {
            laje: Laje {
                nome: nome.to_string(),
                nivel: niveis[nivel_idx].id,
                ambiente: None,
                material: None,
                contorno,
                aberturas,
                elevacao_topo,
                espessura: profundidade,
                fase: fase_lida.unwrap_or(Fase::Existente),
                etiquetas: Vec::new(),
            },
            aberturas_consumidas,
            rebaixos,
            fase_lida: fase_lida.is_some(),
        })
    }
}

struct LajeLida {
    laje: Laje,
    aberturas_consumidas: Vec<(u32, String)>,
    /// Vãos que cruzam só parte da espessura (rebaixos): `(id, tipo, GlobalId, nome)`. Ficam de fora.
    rebaixos: Vec<(u32, String, String, String)>,
    fase_lida: bool,
}

fn nome_ou_padrao(e: &ifc_lite_core::DecodedEntity, padrao: &str) -> String {
    e.get_string(2)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(padrao)
        .to_string()
}

fn normalizar_angulo(mut a: f64) -> f64 {
    while a <= -180.0 {
        a += 360.0;
    }
    while a > 180.0 {
        a -= 360.0;
    }
    if a.abs() < 1e-6 || (a.abs() - 180.0).abs() < 1e-6 {
        0.0
    } else {
        a
    }
}

/// Extrai `(centro, largura, profundidade, angulo_graus)` de 4 pontos que formam um retângulo
/// (mesmo girado no plano).
fn retangulo_orientado(
    pontos: &[PontoPlanta],
) -> Result<(PontoPlanta, f64, f64, f64), MotivoReferencia> {
    if pontos.len() != 4 {
        return Err(MotivoReferencia::PerfilNaoRetangular);
    }
    let cx = pontos.iter().map(|p| p.x).sum::<f64>() * 0.25;
    let cy = pontos.iter().map(|p| p.y).sum::<f64>() * 0.25;
    let centro = PontoPlanta::novo(cx, cy);
    let dx0 = pontos[1].x - pontos[0].x;
    let dy0 = pontos[1].y - pontos[0].y;
    let dx1 = pontos[2].x - pontos[1].x;
    let dy1 = pontos[2].y - pontos[1].y;
    let l0 = dx0.hypot(dy0);
    let l1 = dx1.hypot(dy1);
    if l0 <= TOLERANCIA_MM || l1 <= TOLERANCIA_MM {
        return Err(MotivoReferencia::DimensaoNula);
    }
    let produto_escalar = produto([dx0 / l0, dy0 / l0, 0.0], [dx1 / l1, dy1 / l1, 0.0]);
    if produto_escalar.abs() > TOLERANCIA_ANGULAR {
        return Err(MotivoReferencia::PerfilNaoRetangular);
    }
    // Verifica que os outros dois lados fecham o retângulo.
    let dx2 = pontos[3].x - pontos[2].x;
    let dy2 = pontos[3].y - pontos[2].y;
    let dx3 = pontos[0].x - pontos[3].x;
    let dy3 = pontos[0].y - pontos[3].y;
    if (dx0 + dx2).hypot(dy0 + dy2) > TOLERANCIA_MM || (dx1 + dx3).hypot(dy1 + dy3) > TOLERANCIA_MM
    {
        return Err(MotivoReferencia::PerfilNaoRetangular);
    }
    let angulo = normalizar_angulo(dy0.atan2(dx0).to_degrees());
    Ok((centro, l0, l1, angulo))
}

fn checar_limite(pontos: &[PontoPlanta]) -> Result<(), MotivoReferencia> {
    let pares: Vec<[f64; 2]> = pontos.iter().map(|p| [p.x, p.y]).collect();
    if !dentro_do_limite(&pares) {
        return Err(MotivoReferencia::CoordenadaForaDoLimite);
    }
    Ok(())
}

fn para_planta_verificado(
    pts_3d: &[[f64; 3]],
    t: &Transformacao,
) -> Result<Vec<PontoPlanta>, MotivoReferencia> {
    let pares: Vec<[f64; 2]> = pts_3d
        .iter()
        .map(|p| {
            let m = t.aplicar(*p);
            [m[0], m[1]]
        })
        .collect();
    if !dentro_do_limite(&pares) {
        return Err(MotivoReferencia::CoordenadaForaDoLimite);
    }
    let pontos = pontos_planta(&pares);
    poligono_simples(&pontos)
        .map_err(|d| MotivoReferencia::ContornoNaoSimples(format!("{d:?}")))?;
    Ok(pontos)
}
