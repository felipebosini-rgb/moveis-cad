//! Paredes, aberturas, cômodos, pisos e forros.

use std::collections::BTreeMap;

use modelo::{
    Cobertura, Comodo, Id, Laje, Parede, PerfilPilar, Pilar, PontoPlanta, TOLERANCIA_POLIGONO, Viga,
};
use quantitativos::{EixoDeParede, trecho_da_abertura};

use crate::construtor::{
    ChaveNivel, Construtor, Quantidade, Valor, estado_da_fase, expandir, na_faixa, nome_da_fase,
};
use crate::step::{Ref, guid_derivado, guid_ifc, rotulo};

const MM2_POR_M2: f64 = 1_000_000.0;
const MM3_POR_M3: f64 = 1_000_000_000.0;

/// Uma parede já escrita, para as aberturas encontrarem.
pub(crate) struct ParedeIfc {
    pub objeto: Ref,
    pub colocacao: Ref,
    pub nome: String,
    pub comprimento: f64,
    pub faixa: (f64, f64),
    pub altura: f64,
    pub nivel: ChaveNivel,
    /// Se a parede tem corpo (comprimento, espessura e altura maiores que zero).
    pub tem_corpo: bool,
}

/// Os cômodos escritos e as coberturas que cada um recebe (relação escrita no fim).
#[derive(Default)]
pub(crate) struct Espacos {
    pub objetos: BTreeMap<Id<Comodo>, Ref>,
    pub coberturas: BTreeMap<Id<Comodo>, Vec<Ref>>,
}

/// Medida que não passa de zero: o IFC exige comprimento positivo, e o que arredonda para `0.`
/// na escrita (4 casas) também não serve.
fn aprox_zero(v: f64) -> bool {
    v <= TOLERANCIA_POLIGONO
}

impl Construtor<'_> {
    fn fora_da_faixa(&mut self, quem: &str) {
        self.aviso(
            "IF011",
            format!("{quem}: tem medida acima de 1.000 km (ou não numérica); ficou de fora"),
        );
    }

    pub fn paredes(&mut self) -> BTreeMap<Id<Parede>, ParedeIfc> {
        let mut escritas = BTreeMap::new();
        if !self.perfil.incluir.paredes {
            return escritas;
        }
        let projeto = self.projeto;
        for (indice, (id, parede)) in projeto.paredes().iter().enumerate() {
            let Some(ambiente) = projeto.obter(parede.ambiente) else {
                self.aviso(
                    "IF009",
                    "parede de um ambiente que não existe: ficou de fora",
                );
                continue;
            };
            let n = (indice + 1).to_string();
            let nome = expandir(
                &self.perfil.nomes.parede,
                &[("{n}", &n), ("{ambiente}", &ambiente.nome)],
            );
            if !na_faixa(&[
                parede.inicio.x,
                parede.inicio.y,
                parede.fim.x,
                parede.fim.y,
                parede.espessura,
                parede.altura,
            ]) {
                self.fora_da_faixa(&nome);
                continue;
            }
            let base = *id.uuid().as_bytes();
            let nivel = self.chave_do_nivel_da_parede(parede);
            let eixo = EixoDeParede::de(parede);
            let comprimento = eixo.comprimento();
            let faixa = eixo.faixa();
            let u = if aprox_zero(comprimento) {
                (1.0, 0.0)
            } else {
                (
                    (parede.fim.x - parede.inicio.x) / comprimento,
                    (parede.fim.y - parede.inicio.y) / comprimento,
                )
            };
            let eixo3 = self.eixo3(
                [parede.inicio.x, parede.inicio.y, 0.0],
                [0.0, 0.0, 1.0],
                [u.0, u.1, 0.0],
            );
            let colocacao_do_nivel = self.nivel(nivel).colocacao;
            let colocacao = self.colocacao(Some(colocacao_do_nivel), eixo3);
            let tem_corpo = !aprox_zero(comprimento)
                && !aprox_zero(parede.espessura)
                && !aprox_zero(parede.altura);
            let representacao = if tem_corpo {
                let perfil = self.perfil_retangulo(
                    comprimento / 2.0,
                    (faixa.0 + faixa.1) / 2.0,
                    comprimento,
                    parede.espessura,
                );
                let solido = self.extrusao(perfil, self.eixo_identidade, parede.altura);
                self.corpo(&[solido]).to_string()
            } else {
                self.aviso(
                    "IF001",
                    format!(
                        "{nome}: comprimento, espessura ou altura zero; a parede foi escrita sem corpo"
                    ),
                );
                "$".to_owned()
            };
            let objeto = self.e.nova(format!(
                "IFCWALL('{}',{},{},$,$,{colocacao},{representacao},$,.STANDARD.)",
                guid_ifc(base),
                self.dono,
                rotulo(&nome)
            ));
            self.nivel(nivel).contidos.push(objeto);
            self.pset(
                base,
                objeto,
                "Pset_WallCommon",
                vec![("Status", Valor::Estado(estado_da_fase(parede.fase)))],
            );
            self.qto(
                base,
                objeto,
                "Qto_WallBaseQuantities",
                vec![
                    ("Length", Quantidade::Comprimento(comprimento)),
                    ("Width", Quantidade::Comprimento(parede.espessura)),
                    ("Height", Quantidade::Comprimento(parede.altura)),
                    (
                        "GrossFootprintArea",
                        Quantidade::Area(comprimento * parede.espessura / MM2_POR_M2),
                    ),
                    (
                        "GrossVolume",
                        Quantidade::Volume(
                            comprimento * parede.espessura * parede.altura / MM3_POR_M3,
                        ),
                    ),
                ],
            );
            self.pset(
                base,
                objeto,
                "Axiordos",
                vec![
                    ("Fase", Valor::Rotulo(nome_da_fase(parede.fase).to_owned())),
                    ("Ambiente", Valor::Rotulo(ambiente.nome.clone())),
                ],
            );
            self.contagens.paredes += 1;
            escritas.insert(
                id,
                ParedeIfc {
                    objeto,
                    colocacao,
                    nome,
                    comprimento,
                    faixa,
                    altura: parede.altura,
                    nivel,
                    tem_corpo,
                },
            );
        }
        escritas
    }

    pub fn aberturas(&mut self, paredes: &BTreeMap<Id<Parede>, ParedeIfc>) {
        if !self.perfil.incluir.paredes || !self.perfil.incluir.aberturas {
            return;
        }
        let projeto = self.projeto;
        let (mut portas, mut janelas, mut vaos) = (0usize, 0usize, 0usize);
        for (id, ab) in projeto.aberturas().iter() {
            let (modelo_do_nome, n) = match ab.tipo {
                modelo::TipoAbertura::Porta => {
                    portas += 1;
                    (self.perfil.nomes.porta.clone(), portas)
                }
                modelo::TipoAbertura::Janela => {
                    janelas += 1;
                    (self.perfil.nomes.janela.clone(), janelas)
                }
                modelo::TipoAbertura::Vao => {
                    vaos += 1;
                    (self.perfil.nomes.vao.clone(), vaos)
                }
            };
            let ambiente = projeto
                .obter(ab.parede)
                .and_then(|p| projeto.obter(p.ambiente))
                .map_or("", |a| a.nome.as_str());
            let n = n.to_string();
            let nome = expandir(&modelo_do_nome, &[("{n}", &n), ("{ambiente}", ambiente)]);
            let Some(parede) = paredes.get(&ab.parede) else {
                self.aviso(
                    "IF009",
                    format!("{nome}: a parede dela não foi escrita; a abertura ficou de fora"),
                );
                continue;
            };
            if !na_faixa(&[ab.posicao, ab.largura, ab.altura, ab.peitoril]) {
                self.fora_da_faixa(&nome);
                continue;
            }
            if !parede.tem_corpo {
                self.aviso(
                    "IF002",
                    format!(
                        "{nome}: a {} não tem corpo; a abertura ficou de fora",
                        parede.nome
                    ),
                );
                continue;
            }
            let Some((s0, s1)) = trecho_da_abertura(parede.comprimento, ab.posicao, ab.largura)
            else {
                self.aviso(
                    "IF002",
                    format!(
                        "{nome}: não sobra trecho dentro da {}; a abertura ficou de fora",
                        parede.nome
                    ),
                );
                continue;
            };
            let topo = (ab.peitoril + ab.altura).min(parede.altura);
            // Largura ou altura que não passa de zero (ou que arredonda para zero na escrita)
            // não tem como virar vazio.
            if aprox_zero(s1 - s0) || aprox_zero(topo - ab.peitoril) {
                self.aviso(
                    "IF002",
                    format!(
                        "{nome}: sem largura ou altura útil dentro da {}; a abertura ficou de fora",
                        parede.nome
                    ),
                );
                continue;
            }
            if s1 - s0 < ab.largura - TOLERANCIA_POLIGONO {
                self.aviso(
                    "IF003",
                    format!(
                        "{nome}: passa do fim da {}; a largura foi reduzida de {:.0} para {:.0} mm",
                        parede.nome,
                        ab.largura,
                        s1 - s0
                    ),
                );
            }
            if topo < ab.peitoril + ab.altura - TOLERANCIA_POLIGONO {
                self.aviso(
                    "IF003",
                    format!(
                        "{nome}: passa do alto da {}; a altura foi reduzida de {:.0} para {:.0} mm",
                        parede.nome,
                        ab.altura,
                        topo - ab.peitoril
                    ),
                );
            }
            let largura = s1 - s0;
            let altura = topo - ab.peitoril;
            let centro_y = (parede.faixa.0 + parede.faixa.1) / 2.0;
            let espessura = parede.faixa.1 - parede.faixa.0;
            let base = *id.uuid().as_bytes();
            let guid = guid_ifc(base);

            // O vazio na parede. Vão sem folha: o vazio é o próprio vão, então leva o Id dele
            // (o GlobalId da abertura). Porta e janela: o vazio tem GlobalId derivado, e a folha
            // leva o da abertura.
            let guid_do_vazio = match ab.tipo {
                modelo::TipoAbertura::Vao => guid.clone(),
                _ => guid_derivado(base, "vazio"),
            };
            let eixo_vazio = self.eixo3([s0, 0.0, ab.peitoril], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let colocacao_vazio = self.colocacao(Some(parede.colocacao), eixo_vazio);
            let perfil_vazio = self.perfil_retangulo(largura / 2.0, centro_y, largura, espessura);
            let solido_vazio = self.extrusao(perfil_vazio, self.eixo_identidade, altura);
            let corpo_vazio = self.corpo(&[solido_vazio]);
            let nome_do_vazio = expandir(&self.perfil.nomes.vazio, &[("{objeto}", &nome)]);
            let vazio = self.e.nova(format!(
                "IFCOPENINGELEMENT('{}',{},{},$,$,{colocacao_vazio},{corpo_vazio},$,.OPENING.)",
                guid_do_vazio,
                self.dono,
                rotulo(&nome_do_vazio)
            ));
            self.e.nova(format!(
                "IFCRELVOIDSELEMENT('{}',{},$,$,{},{vazio})",
                guid_derivado(base, "rel-vazio"),
                self.dono,
                parede.objeto
            ));

            // A folha (porta ou janela). O vão sem folha fica só com o vazio.
            let fase = nome_da_fase(ab.fase);
            let (entidade, conjunto, predefinido) = match ab.tipo {
                modelo::TipoAbertura::Porta => ("IFCDOOR", "Pset_DoorCommon", ".DOOR."),
                modelo::TipoAbertura::Janela => ("IFCWINDOW", "Pset_WindowCommon", ".WINDOW."),
                modelo::TipoAbertura::Vao => {
                    self.pset(
                        base,
                        vazio,
                        "Axiordos",
                        vec![
                            ("Fase", Valor::Rotulo(fase.to_owned())),
                            ("Ambiente", Valor::Rotulo(ambiente.to_owned())),
                        ],
                    );
                    self.contagens.vaos += 1;
                    continue;
                }
            };
            let eixo_folha = self.eixo3([s0, 0.0, ab.peitoril], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let colocacao_folha = self.colocacao(Some(parede.colocacao), eixo_folha);
            let folha = self.perfil.espessura_da_folha_mm.min(espessura);
            let perfil_folha = self.perfil_retangulo(largura / 2.0, centro_y, largura, folha);
            let solido_folha = self.extrusao(perfil_folha, self.eixo_identidade, altura);
            let corpo_folha = self.corpo(&[solido_folha]);
            let objeto = self.e.nova(format!(
                "{entidade}('{guid}',{},{},$,$,{colocacao_folha},{corpo_folha},$,{},{},{predefinido},.NOTDEFINED.,$)",
                self.dono,
                rotulo(&nome),
                self.e.real(altura),
                self.e.real(largura)
            ));
            self.e.nova(format!(
                "IFCRELFILLSELEMENT('{}',{},$,$,{vazio},{objeto})",
                guid_derivado(base, "rel-folha"),
                self.dono
            ));
            self.nivel(parede.nivel).contidos.push(objeto);
            self.pset(
                base,
                objeto,
                conjunto,
                vec![("Status", Valor::Estado(estado_da_fase(ab.fase)))],
            );
            self.pset(
                base,
                objeto,
                "Axiordos",
                vec![
                    ("Fase", Valor::Rotulo(fase.to_owned())),
                    ("Ambiente", Valor::Rotulo(ambiente.to_owned())),
                    ("Peitoril", Valor::Comprimento(ab.peitoril)),
                ],
            );
            if matches!(ab.tipo, modelo::TipoAbertura::Porta) {
                self.contagens.portas += 1;
            } else {
                self.contagens.janelas += 1;
            }
        }
    }

    pub fn comodos(&mut self) -> Espacos {
        let mut espacos = Espacos::default();
        if !self.perfil.incluir.comodos {
            return espacos;
        }
        let projeto = self.projeto;
        for (indice, (id, comodo)) in projeto.comodos().iter().enumerate() {
            let Some(pe_direito) = projeto.pe_direito_efetivo(id) else {
                self.aviso(
                    "IF009",
                    format!("{}: cômodo sem nível: ficou de fora", comodo.nome),
                );
                continue;
            };
            let chave = ChaveNivel::Real(comodo.nivel);
            if !self.niveis.contains_key(&chave) {
                self.aviso(
                    "IF009",
                    format!("{}: cômodo sem nível: ficou de fora", comodo.nome),
                );
                continue;
            }
            if !na_faixa(&[pe_direito]) {
                self.fora_da_faixa(&comodo.nome);
                continue;
            }
            let base = *id.uuid().as_bytes();
            let (origem, pontos) = contorno_local(&comodo.contorno);
            let eixo = self.eixo3([origem.0, origem.1, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let colocacao_do_nivel = self.nivel(chave).colocacao;
            let colocacao = self.colocacao(Some(colocacao_do_nivel), eixo);
            let representacao = if aprox_zero(pe_direito) {
                self.aviso(
                    "IF012",
                    format!(
                        "{}: pé-direito zero; o cômodo foi escrito sem corpo",
                        comodo.nome
                    ),
                );
                "$".to_owned()
            } else {
                let perfil = self.perfil_poligono(&pontos);
                let solido = self.extrusao(perfil, self.eixo_identidade, pe_direito);
                self.corpo(&[solido]).to_string()
            };
            let ambiente = comodo
                .ambiente
                .and_then(|a| projeto.obter(a))
                .map(|a| a.nome.clone());
            let n = (indice + 1).to_string();
            let nome_curto = expandir(
                &self.perfil.nomes.comodo,
                &[
                    ("{n}", &n),
                    ("{comodo}", &comodo.nome),
                    ("{ambiente}", ambiente.as_deref().unwrap_or("")),
                ],
            );
            let objeto = self.e.nova(format!(
                "IFCSPACE('{}',{},{},$,$,{colocacao},{representacao},{},.ELEMENT.,.INTERNAL.,$)",
                guid_ifc(base),
                self.dono,
                rotulo(&nome_curto),
                rotulo(&comodo.nome)
            ));
            self.nivel(chave).espacos.push(objeto);
            self.qto(
                base,
                objeto,
                "Qto_SpaceBaseQuantities",
                vec![
                    ("Height", Quantidade::Comprimento(pe_direito)),
                    ("NetFloorArea", Quantidade::Area(comodo.area() / MM2_POR_M2)),
                    ("NetPerimeter", Quantidade::Comprimento(comodo.perimetro())),
                ],
            );
            if let Some(ambiente) = ambiente {
                self.pset(
                    base,
                    objeto,
                    "Axiordos",
                    vec![("Ambiente", Valor::Rotulo(ambiente))],
                );
            }
            self.contagens.comodos += 1;
            espacos.objetos.insert(id, objeto);
        }
        espacos
    }

    pub fn pisos(&mut self, espacos: &mut Espacos) {
        if !self.perfil.incluir.pisos {
            return;
        }
        let projeto = self.projeto;
        for (indice, (id, piso)) in projeto.pisos().iter().enumerate() {
            let Some(comodo) = projeto.obter(piso.comodo) else {
                self.aviso("IF009", "piso de um cômodo que não existe: ficou de fora");
                continue;
            };
            let contorno = piso.contorno.as_deref().unwrap_or(&comodo.contorno);
            let area = projeto.area_efetiva_piso(id).unwrap_or(0.0);
            let n = (indice + 1).to_string();
            let nome = expandir(
                &self.perfil.nomes.piso,
                &[
                    ("{n}", &n),
                    ("{comodo}", &comodo.nome),
                    ("{acabamento}", &piso.acabamento),
                ],
            );
            // O piso fica abaixo da cota do piso acabado: o topo dele é a elevação do nível.
            let escrito = self.cobertura(
                CoberturaPedida {
                    id_base: *id.uuid().as_bytes(),
                    nome,
                    comodo: piso.comodo,
                    contorno,
                    area_mm2: area,
                    base_z: -piso.espessura,
                    espessura: piso.espessura,
                    tipo: ".FLOORING.",
                    conjunto: "Pset_CoveringCommon",
                    acabamento: &piso.acabamento,
                    material: piso.material,
                    fase: piso.fase,
                },
                espacos,
            );
            if escrito {
                self.contagens.pisos += 1;
            }
        }
    }

    pub fn forros(&mut self, espacos: &mut Espacos) {
        if !self.perfil.incluir.forros {
            return;
        }
        let projeto = self.projeto;
        for (indice, (id, forro)) in projeto.forros().iter().enumerate() {
            let Some(comodo) = projeto.obter(forro.comodo) else {
                self.aviso("IF009", "forro de um cômodo que não existe: ficou de fora");
                continue;
            };
            let contorno = forro.contorno.as_deref().unwrap_or(&comodo.contorno);
            let area = projeto.area_efetiva_forro(id).unwrap_or(0.0);
            let n = (indice + 1).to_string();
            let nome = expandir(
                &self.perfil.nomes.forro,
                &[
                    ("{n}", &n),
                    ("{comodo}", &comodo.nome),
                    ("{acabamento}", &forro.acabamento),
                ],
            );
            // A altura é a da face de baixo do forro; a espessura vai para cima.
            let escrito = self.cobertura(
                CoberturaPedida {
                    id_base: *id.uuid().as_bytes(),
                    nome,
                    comodo: forro.comodo,
                    contorno,
                    area_mm2: area,
                    base_z: forro.altura,
                    espessura: forro.espessura,
                    tipo: ".CEILING.",
                    conjunto: "Pset_CoveringCommon",
                    acabamento: &forro.acabamento,
                    material: forro.material,
                    fase: forro.fase,
                },
                espacos,
            );
            if escrito {
                self.contagens.forros += 1;
            }
        }
    }

    /// Exporta as coberturas como `IfcRoof` agregando um `IfcSlab` (.ROOF.) por água.
    pub fn coberturas(&mut self) {
        if !self.perfil.incluir.coberturas {
            return;
        }
        let projeto = self.projeto;
        for (indice, (id, cob)) in projeto.coberturas().iter().enumerate() {
            let chave = ChaveNivel::Real(cob.nivel);
            let Some(nivel) = projeto.obter(cob.nivel) else {
                continue;
            };
            if !self.niveis.contains_key(&chave) || cob.contorno.len() < 3 {
                continue;
            }
            let z_base = nivel.pe_direito;
            // Sem águas, a laje sai com o beiral de todas as arestas (mesmo contorno do 3D e do corte).
            let base_desenho = if cob.aguas.is_empty() {
                cob.contorno_sem_aguas()
            } else {
                cob.contorno.clone()
            };
            let (origem, pontos) = contorno_local(&base_desenho);
            let colocacao_do_nivel = self.nivel(chave).colocacao;
            let eixo_roof = self.eixo3(
                [origem.0, origem.1, z_base],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
            );
            let colocacao_roof = self.colocacao(Some(colocacao_do_nivel), eixo_roof);
            let nome = format!("Cobertura {}", indice + 1);
            let id_base = *id.uuid().as_bytes();
            // S1 ou S6: telhado sem esqueleto reto sai como uma laje plana no contorno (FLAT_ROOF).
            let plana = cob.telhado_sem_esqueleto();
            // M7: uma água com caimento sai como telhado de uma água (SHED); sem caimento, laje plana.
            let uma_agua_com_caimento = cob.aguas.len() == 1
                && plano_da_agua(cob, 0, (origem.0, origem.1))
                    .is_some_and(|p| p.normal[2] < 1.0 - 1e-9);
            let tipo_roof = if plana || cob.aguas.is_empty() {
                ".FLAT_ROOF."
            } else if cob.aguas.len() == 1 {
                if uma_agua_com_caimento {
                    ".SHED_ROOF."
                } else {
                    ".FLAT_ROOF."
                }
            } else if cob.aguas.len() == 2 {
                ".GABLE_ROOF."
            } else {
                ".HIP_ROOF."
            };
            let roof = self.e.nova(format!(
                "IFCROOF('{}',{},{},$,$,{colocacao_roof},$,$,{tipo_roof})",
                guid_ifc(id_base),
                self.dono,
                rotulo(&nome),
            ));
            self.nivel(chave).contidos.push(roof);

            let num_aguas = if plana { 1 } else { cob.aguas.len().max(1) };
            let mut filhos = Vec::with_capacity(num_aguas);
            for k in 0..num_aguas {
                let mut bytes_agua = id_base;
                bytes_agua[15] = bytes_agua[15].wrapping_add((k + 1) as u8);
                // Cada água tem o próprio plano inclinado e a própria região (a mesma do 3D e do
                // corte). Sem águas, sem região válida, ou sem esqueleto reto (S1 ou S6), a laje fica
                // plana no contorno.
                let plano = if plana {
                    None
                } else {
                    plano_da_agua(cob, k, (origem.0, origem.1))
                };
                let (colocacao_agua, perfil) = match plano {
                    Some(plano) => {
                        let eixo = self.eixo3(plano.origem, plano.normal, plano.eixo_x);
                        let colocacao = self.colocacao(Some(colocacao_roof), eixo);
                        (colocacao, self.perfil_poligono(&plano.contorno))
                    }
                    None => (
                        self.colocacao(Some(colocacao_roof), self.eixo_identidade),
                        self.perfil_poligono(&pontos),
                    ),
                };
                let solido = self.extrusao(perfil, self.eixo_identidade, 120.0);
                let corpo = self.corpo(&[solido]);
                let nome_agua = format!("{nome} - Agua {}", k + 1);
                let slab = self.e.nova(format!(
                    "IFCSLAB('{}',{},{},$,$,{colocacao_agua},{corpo},$,.ROOF.)",
                    guid_ifc(bytes_agua),
                    self.dono,
                    rotulo(&nome_agua),
                ));
                filhos.push(slab);
            }
            let mut bytes_rel = id_base;
            bytes_rel[14] = bytes_rel[14].wrapping_add(1);
            let lista_filhos = crate::construtor::lista(&filhos);
            self.e.nova(format!(
                "IFCRELAGGREGATES('{}',{},$,$,{roof},({lista_filhos}))",
                guid_ifc(bytes_rel),
                self.dono,
            ));
            self.contagens.coberturas += 1;
        }
    }

    /// Exporta escadas como `IfcStair` e rampas como `IfcRamp`.
    pub fn escadas(&mut self) {
        if !self.perfil.incluir.escadas {
            return;
        }
        let projeto = self.projeto;
        for (indice, (id, esc)) in projeto.escadas().iter().enumerate() {
            let chave = ChaveNivel::Real(esc.nivel_saida);
            let (Some(n_saida), Some(n_chegada)) = (
                projeto.obter(esc.nivel_saida),
                projeto.obter(esc.nivel_chegada),
            ) else {
                continue;
            };
            if !self.niveis.contains_key(&chave) {
                continue;
            }
            let desnivel = n_chegada.elevacao - n_saida.elevacao;
            if desnivel <= 1.0 {
                continue;
            }
            // A: a mesma conta de lances do 3D, da planta e do corte. Um sólido por piso e um do
            // patamar, como no 3D; a rampa tem um sólido inclinado por lance e o patamar plano.
            let resolvida = modelo::resolver_escada(esc, n_saida.elevacao, n_chegada.elevacao);
            let colocacao_do_nivel = self.nivel(chave).colocacao;
            let meia_l = esc.largura / 2.0;
            let mut solidos = Vec::new();
            // Relativas ao nível de saída (o objeto está nele).
            let base = n_saida.elevacao;
            match esc.tipo {
                modelo::TipoDeEscada::Escada => {
                    for lance in &resolvida.lances {
                        let comp = lance.comprimento();
                        if lance.pisos == 0 || lance.piso <= 1e-6 || comp <= 1e-6 {
                            continue;
                        }
                        let (ux, uy) = (
                            (lance.fim.x - lance.inicio.x) / comp,
                            (lance.fim.y - lance.inicio.y) / comp,
                        );
                        for k in 0..lance.pisos {
                            let d0 = f64::from(k) * lance.piso;
                            let d1 = (f64::from(k + 1) * lance.piso).min(comp);
                            let origem = [lance.inicio.x + ux * d0, lance.inicio.y + uy * d0, 0.0];
                            let eixo = self.eixo3(origem, [0.0, 0.0, 1.0], [ux, uy, 0.0]);
                            let perfil = self.perfil_poligono(&[
                                (0.0, -meia_l),
                                (d1 - d0, -meia_l),
                                (d1 - d0, meia_l),
                                (0.0, meia_l),
                            ]);
                            let altura =
                                (lance.z_saida - base) + f64::from(k + 1) * resolvida.espelho;
                            solidos.push(self.extrusao(perfil, eixo, altura));
                        }
                    }
                }
                modelo::TipoDeEscada::Rampa => {
                    for lance in &resolvida.lances {
                        let comp = lance.comprimento();
                        if comp <= 1e-6 {
                            continue;
                        }
                        let (ux, uy) = (
                            (lance.fim.x - lance.inicio.x) / comp,
                            (lance.fim.y - lance.inicio.y) / comp,
                        );
                        // Plano vertical ao longo do lance (X = lance, Y = para cima), que sai
                        // pela largura: a rampa sobe de z_saida a z_chegada, com 150 de espessura.
                        // A lateral (-n, com n a normal à esquerda) sai do lado esquerdo do lance,
                        // meia largura para cada lado do eixo.
                        let lateral = [uy, -ux, 0.0];
                        let origem = [
                            lance.inicio.x - lateral[0] * meia_l,
                            lance.inicio.y - lateral[1] * meia_l,
                            0.0,
                        ];
                        let eixo = self.eixo3(origem, lateral, [ux, uy, 0.0]);
                        let z0 = lance.z_saida - base;
                        let z1 = lance.z_chegada - base;
                        let perfil = self.perfil_poligono(&[
                            (0.0, z0 - 150.0),
                            (comp, z1 - 150.0),
                            (comp, z1),
                            (0.0, z0),
                        ]);
                        solidos.push(self.extrusao(perfil, eixo, esc.largura));
                    }
                }
            }
            if let Some(patamar) = &resolvida.patamar {
                // Laje do patamar: o contorno, de 150 de espessura, acabando na cota do patamar.
                let pontos: Vec<(f64, f64)> = patamar.contorno.iter().map(|q| (q.x, q.y)).collect();
                let eixo = self.eixo3(
                    [0.0, 0.0, patamar.z - base - 150.0],
                    [0.0, 0.0, 1.0],
                    [1.0, 0.0, 0.0],
                );
                let perfil = self.perfil_poligono(&pontos);
                solidos.push(self.extrusao(perfil, eixo, 150.0));
            }
            // MEN-1: sem sólido nenhum (L com giro acima de 150 graus e poucos espelhos) não sai objeto:
            // o IFC4 não aceita `Items` vazio.
            if solidos.is_empty() {
                continue;
            }
            let colocacao = self.colocacao(Some(colocacao_do_nivel), self.eixo_identidade);
            let corpo = self.corpo(&solidos);
            let id_base = *id.uuid().as_bytes();
            let reta = matches!(esc.caminho, modelo::CaminhoDaEscada::Reta { .. });
            let em_u = matches!(esc.caminho, modelo::CaminhoDaEscada::EmU { .. });
            let objeto = match esc.tipo {
                modelo::TipoDeEscada::Escada => {
                    let nome = format!("Escada {}", indice + 1);
                    let tipo = if reta {
                        ".STRAIGHT_RUN_STAIR."
                    } else if em_u {
                        ".HALF_TURN_STAIR."
                    } else {
                        ".QUARTER_TURN_STAIR."
                    };
                    self.e.nova(format!(
                        "IFCSTAIR('{}',{},{},$,$,{colocacao},{corpo},$,{tipo})",
                        guid_ifc(id_base),
                        self.dono,
                        rotulo(&nome),
                    ))
                }
                modelo::TipoDeEscada::Rampa => {
                    let nome = format!("Rampa {}", indice + 1);
                    let tipo = if reta {
                        ".STRAIGHT_RUN_RAMP."
                    } else if em_u {
                        ".HALF_TURN_RAMP."
                    } else {
                        ".QUARTER_TURN_RAMP."
                    };
                    self.e.nova(format!(
                        "IFCRAMP('{}',{},{},$,$,{colocacao},{corpo},$,{tipo})",
                        guid_ifc(id_base),
                        self.dono,
                        rotulo(&nome),
                    ))
                }
            };
            self.nivel(chave).contidos.push(objeto);
            self.contagens.escadas += 1;
        }
    }

    /// Escreve um piso ou forro. `false` se ficou de fora.
    fn cobertura(&mut self, c: CoberturaPedida<'_>, espacos: &mut Espacos) -> bool {
        let Some(comodo) = self.projeto.obter(c.comodo) else {
            return false;
        };
        let chave = ChaveNivel::Real(comodo.nivel);
        if !self.niveis.contains_key(&chave) {
            self.aviso(
                "IF009",
                format!("{}: cômodo sem nível: ficou de fora", c.nome),
            );
            return false;
        }
        if !na_faixa(&[c.base_z, c.espessura]) {
            self.fora_da_faixa(&c.nome);
            return false;
        }
        let (origem, pontos) = contorno_local(c.contorno);
        let eixo = self.eixo3(
            [origem.0, origem.1, c.base_z],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
        );
        let colocacao_do_nivel = self.nivel(chave).colocacao;
        let colocacao = self.colocacao(Some(colocacao_do_nivel), eixo);
        let material = c
            .material
            .and_then(|m| self.material(m).map(|(_, estilo)| estilo));
        let representacao = if aprox_zero(c.espessura) {
            self.aviso(
                "IF004",
                format!(
                    "{}: espessura zero; a cobertura foi escrita sem corpo",
                    c.nome
                ),
            );
            "$".to_owned()
        } else {
            let perfil = self.perfil_poligono(&pontos);
            let solido = self.extrusao(perfil, self.eixo_identidade, c.espessura);
            if let Some(estilo) = material {
                self.pintar(solido, estilo);
            }
            self.corpo(&[solido]).to_string()
        };
        let objeto = self.e.nova(format!(
            "IFCCOVERING('{}',{},{},$,$,{colocacao},{representacao},$,{})",
            guid_ifc(c.id_base),
            self.dono,
            rotulo(&c.nome),
            c.tipo
        ));
        self.nivel(chave).contidos.push(objeto);
        espacos.coberturas.entry(c.comodo).or_default().push(objeto);
        if let Some(m) = c.material {
            self.usar_material(m, objeto);
        }
        self.pset(
            c.id_base,
            objeto,
            c.conjunto,
            vec![("Status", Valor::Estado(estado_da_fase(c.fase)))],
        );
        self.qto(
            c.id_base,
            objeto,
            "Qto_CoveringBaseQuantities",
            vec![
                ("GrossArea", Quantidade::Area(c.area_mm2 / MM2_POR_M2)),
                ("NetArea", Quantidade::Area(c.area_mm2 / MM2_POR_M2)),
            ],
        );
        self.pset(
            c.id_base,
            objeto,
            "Axiordos",
            vec![
                ("Acabamento", Valor::Rotulo(c.acabamento.to_owned())),
                ("Fase", Valor::Rotulo(nome_da_fase(c.fase).to_owned())),
                ("Comodo", Valor::Rotulo(comodo.nome.clone())),
            ],
        );
        true
    }

    pub fn pilares(&mut self) {
        let projeto = self.projeto;
        let lista: Vec<(Id<Pilar>, Pilar)> = projeto
            .pilares()
            .iter()
            .map(|(id, p)| (id, p.clone()))
            .collect();
        for (id, pilar) in lista {
            let nome = if pilar.nome.trim().is_empty() {
                "Pilar".to_owned()
            } else {
                pilar.nome.clone()
            };
            let base = *id.uuid().as_bytes();
            let nivel = ChaveNivel::Real(pilar.nivel);
            let colocacao_nivel = self.nivel(nivel).colocacao;
            let (centro, perfil_ref, dir_x) = match pilar.perfil {
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade,
                    angulo_graus,
                } => {
                    if !na_faixa(&[
                        centro.x,
                        centro.y,
                        largura,
                        profundidade,
                        pilar.altura,
                        pilar.elevacao_base,
                    ]) {
                        self.fora_da_faixa(&nome);
                        continue;
                    }
                    let rad = angulo_graus.to_radians();
                    let (sin, cos) = rad.sin_cos();
                    let pr = self.perfil_retangulo(0.0, 0.0, largura, profundidade);
                    (centro, pr, [cos, sin, 0.0])
                }
                PerfilPilar::Circular { centro, raio } => {
                    if !na_faixa(&[centro.x, centro.y, raio, pilar.altura, pilar.elevacao_base]) {
                        self.fora_da_faixa(&nome);
                        continue;
                    }
                    let pr = self.perfil_circulo(0.0, 0.0, raio);
                    (centro, pr, [1.0, 0.0, 0.0])
                }
            };
            let eixo3 = self.eixo3(
                [centro.x, centro.y, pilar.elevacao_base],
                [0.0, 0.0, 1.0],
                dir_x,
            );
            let colocacao = self.colocacao(Some(colocacao_nivel), eixo3);
            let solido = self.extrusao(perfil_ref, self.eixo_identidade, pilar.altura);
            let repr = self.corpo(&[solido]);
            let obj = self.e.nova(format!(
                "IFCCOLUMN('{}',{},{},$,$,{colocacao},{repr},$,.COLUMN.)",
                guid_ifc(base),
                self.dono,
                rotulo(&nome),
            ));
            self.nivel(nivel).contidos.push(obj);
            if let Some(m) = pilar.material {
                self.material(m);
                self.usar_material(m, obj);
            }
            self.pset(
                base,
                obj,
                "Pset_ColumnCommon",
                vec![("Status", Valor::Estado(estado_da_fase(pilar.fase)))],
            );
            self.pset(
                base,
                obj,
                "Axiordos",
                vec![("Fase", Valor::Rotulo(nome_da_fase(pilar.fase).to_owned()))],
            );
            self.contagens.pilares += 1;
        }
    }

    pub fn vigas(&mut self) {
        let projeto = self.projeto;
        let lista: Vec<(Id<Viga>, Viga)> = projeto
            .vigas()
            .iter()
            .map(|(id, v)| (id, v.clone()))
            .collect();
        for (id, viga) in lista {
            let nome = if viga.nome.trim().is_empty() {
                "Viga".to_owned()
            } else {
                viga.nome.clone()
            };
            let comp = viga.comprimento();
            if !na_faixa(&[
                viga.inicio.x,
                viga.inicio.y,
                viga.fim.x,
                viga.fim.y,
                viga.largura,
                viga.altura,
                viga.elevacao_base,
            ]) || aprox_zero(comp)
            {
                self.fora_da_faixa(&nome);
                continue;
            }
            let base = *id.uuid().as_bytes();
            let nivel = ChaveNivel::Real(viga.nivel);
            let colocacao_nivel = self.nivel(nivel).colocacao;
            let ux = (viga.fim.x - viga.inicio.x) / comp;
            let uy = (viga.fim.y - viga.inicio.y) / comp;
            let eixo3 = self.eixo3(
                [
                    viga.inicio.x,
                    viga.inicio.y,
                    viga.elevacao_base + viga.altura * 0.5,
                ],
                [ux, uy, 0.0],
                [0.0, 0.0, 1.0],
            );
            let colocacao = self.colocacao(Some(colocacao_nivel), eixo3);
            let perfil_ref = self.perfil_retangulo(0.0, 0.0, viga.altura, viga.largura);
            let solido = self.extrusao(perfil_ref, self.eixo_identidade, comp);
            let repr = self.corpo(&[solido]);
            let obj = self.e.nova(format!(
                "IFCBEAM('{}',{},{},$,$,{colocacao},{repr},$,.BEAM.)",
                guid_ifc(base),
                self.dono,
                rotulo(&nome),
            ));
            self.nivel(nivel).contidos.push(obj);
            if let Some(m) = viga.material {
                self.material(m);
                self.usar_material(m, obj);
            }
            self.pset(
                base,
                obj,
                "Pset_BeamCommon",
                vec![("Status", Valor::Estado(estado_da_fase(viga.fase)))],
            );
            self.pset(
                base,
                obj,
                "Axiordos",
                vec![("Fase", Valor::Rotulo(nome_da_fase(viga.fase).to_owned()))],
            );
            self.contagens.vigas += 1;
        }
    }

    pub fn lajes(&mut self) {
        if !self.perfil.incluir.lajes {
            return;
        }
        let projeto = self.projeto;
        let lista: Vec<(Id<Laje>, Laje)> = projeto
            .lajes()
            .iter()
            .map(|(id, l)| (id, l.clone()))
            .collect();
        for (id, laje) in lista {
            let nivel = ChaveNivel::Real(laje.nivel);
            if !self.niveis.contains_key(&nivel) {
                continue;
            }
            let nome = if laje.nome.trim().is_empty() {
                "Laje".to_owned()
            } else {
                laje.nome.clone()
            };
            if laje.contorno.len() < 3
                || !na_faixa(&[laje.elevacao_topo, laje.espessura])
                || laje.contorno.iter().any(|p| !na_faixa(&[p.x, p.y]))
                || laje
                    .aberturas
                    .iter()
                    .flatten()
                    .any(|p| !na_faixa(&[p.x, p.y]))
            {
                self.fora_da_faixa(&nome);
                continue;
            }
            let base = *id.uuid().as_bytes();
            let colocacao_nivel = self.nivel(nivel).colocacao;
            let eixo3 = self.eixo3(
                [0.0, 0.0, laje.elevacao_topo - laje.espessura],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
            );
            let colocacao = self.colocacao(Some(colocacao_nivel), eixo3);
            let ext: Vec<(f64, f64)> = laje.contorno.iter().map(|p| (p.x, p.y)).collect();
            let perfil_ref = if laje.aberturas.is_empty() {
                self.perfil_poligono(&ext)
            } else {
                let furos: Vec<Vec<(f64, f64)>> = laje
                    .aberturas
                    .iter()
                    .map(|a| a.iter().map(|p| (p.x, p.y)).collect())
                    .collect();
                self.perfil_poligono_com_vazios(&ext, &furos)
            };
            let solido = self.extrusao(perfil_ref, self.eixo_identidade, laje.espessura);
            let repr = self.corpo(&[solido]);
            let obj = self.e.nova(format!(
                "IFCSLAB('{}',{},{},$,$,{colocacao},{repr},$,.FLOOR.)",
                guid_ifc(base),
                self.dono,
                rotulo(&nome),
            ));
            self.nivel(nivel).contidos.push(obj);
            if let Some(m) = laje.material {
                self.material(m);
                self.usar_material(m, obj);
            }
            self.pset(
                base,
                obj,
                "Pset_SlabCommon",
                vec![("Status", Valor::Estado(estado_da_fase(laje.fase)))],
            );
            self.pset(
                base,
                obj,
                "Axiordos",
                vec![("Fase", Valor::Rotulo(nome_da_fase(laje.fase).to_owned()))],
            );
            self.contagens.lajes += 1;
        }
    }
}

struct CoberturaPedida<'a> {
    id_base: [u8; 16],
    nome: String,
    comodo: Id<Comodo>,
    contorno: &'a [PontoPlanta],
    area_mm2: f64,
    base_z: f64,
    espessura: f64,
    tipo: &'static str,
    conjunto: &'static str,
    acabamento: &'a str,
    material: Option<Id<modelo::Material>>,
    fase: modelo::Fase,
}

/// O contorno com as coordenadas relativas ao canto mínimo da caixa envolvente (para o arquivo
/// não carregar coordenadas enormes nos perfis): `(origem, pontos locais)`.
fn contorno_local(contorno: &[PontoPlanta]) -> ((f64, f64), Vec<(f64, f64)>) {
    let x0 = contorno.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let y0 = contorno.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    (
        (x0, y0),
        contorno.iter().map(|p| (p.x - x0, p.y - y0)).collect(),
    )
}

/// Plano de uma água de cobertura, no sistema local da cobertura (z = 0 no nível de base).
struct PlanoDaAgua {
    /// Ponto do plano sobre a aresta de beiral, em coordenadas locais da cobertura.
    origem: [f64; 3],
    /// Normal do plano, apontando para cima.
    normal: [f64; 3],
    /// Direção horizontal ao longo do beiral (eixo X do plano).
    eixo_x: [f64; 3],
    /// Região da água nas coordenadas (x, y) do próprio plano.
    contorno: Vec<(f64, f64)>,
}

/// Geometria inclinada da água `indice`, com a mesma regra do 3D (`malha_da_cobertura`): a região
/// vem de `Cobertura::regiao_da_agua`, a superfície sobe `caimento x distância` para dentro e o
/// beiral desce para fora no mesmo plano. `origem` é o canto do contorno, em mm. `None` se a água
/// não tiver região válida.
fn plano_da_agua(cob: &Cobertura, indice: usize, origem: (f64, f64)) -> Option<PlanoDaAgua> {
    // A geometria sai da cópia de desenho: a água A DEFINIR entra com a média (decisão de 21/12/2026).
    let desenho = cob.para_o_desenho();
    let agua = desenho.aguas.get(indice)?;
    let (ia, ib) = agua.aresta_baixa;
    let pa = *cob.contorno.get(ia)?;
    let pb = *cob.contorno.get(ib)?;
    let regiao = desenho.regiao_da_agua(indice)?;
    let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
    if dx.hypot(dy) <= 1e-6 {
        return None;
    }
    // Normal horizontal da aresta de beiral, para dentro do contorno: a do modelo (a mesma da região).
    let (nx, ny) = desenho.normal_da_agua(indice)?;
    let incl: f64 = agua.caimento.unwrap_or(0.0) / 100.0;
    let s = (1.0 + incl * incl).sqrt();
    // Base do plano: X ao longo do beiral; Y sobe pela água, (n, incl) / s; Z = X x Y para cima.
    let eixo_x = [ny, -nx, 0.0];
    let eixo_y = [nx / s, ny / s, incl / s];
    let normal = [
        eixo_x[1] * eixo_y[2],
        -eixo_x[0] * eixo_y[2],
        eixo_x[0] * eixo_y[1] - eixo_x[1] * eixo_y[0],
    ];
    let mut contorno = Vec::with_capacity(regiao.len());
    for p in &regiao {
        // A região já vem com o beiral (`contorno_afastado`), como no 3D: o ponto é o final.
        let (qx, qy) = (p.x, p.y);
        let d = (qx - pa.x) * nx + (qy - pa.y) * ny;
        let (ux, uy) = (qx - pa.x, qy - pa.y);
        let x = ux * eixo_x[0] + uy * eixo_x[1];
        contorno.push((x, d * s));
    }
    Some(PlanoDaAgua {
        origem: [pa.x - origem.0, pa.y - origem.1, 0.0],
        normal,
        eixo_x,
        contorno,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contorno_local_leva_o_canto_para_a_origem() {
        let c = [
            PontoPlanta::novo(1000.0, 2000.0),
            PontoPlanta::novo(4000.0, 2000.0),
            PontoPlanta::novo(4000.0, 3500.0),
        ];
        let (o, p) = contorno_local(&c);
        assert_eq!(o, (1000.0, 2000.0));
        assert_eq!(p, vec![(0.0, 0.0), (3000.0, 0.0), (3000.0, 1500.0)]);
    }

    /// Cobertura de retângulo 8000 x 6000 com beiral de 600 mm e as águas dadas (caimento 30%).
    fn cobertura_com_aguas(aresta_baixa: &[usize]) -> Cobertura {
        let aguas = aresta_baixa
            .iter()
            .map(|&i| modelo::Agua {
                aresta_baixa: (i, (i + 1) % 4),
                caimento: Some(30.0),
            })
            .collect();
        Cobertura {
            nivel: modelo::Id::<modelo::Nivel>::novo(),
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(8_000.0, 0.0),
                PontoPlanta::novo(8_000.0, 6_000.0),
                PontoPlanta::novo(0.0, 6_000.0),
            ],
            aguas,
            beiral: 600.0,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
        }
    }

    /// Vértices da região de uma água no mundo (x, y, z), como o IFC os escreve: no plano da água, o
    /// ponto (x, y) vira `origem + x * eixo_x + d * n` no chão, com `z = d * caimento` e `d = y / s`.
    fn vertices_no_mundo(cob: &Cobertura, indice: usize) -> Vec<[f64; 3]> {
        let plano = plano_da_agua(cob, indice, (0.0, 0.0)).expect("plano da água");
        let (nx, ny) = cob.normal_da_agua(indice).expect("normal");
        let incl = cob.para_o_desenho().aguas[indice].caimento.unwrap_or(0.0) / 100.0;
        let s = (1.0 + incl * incl).sqrt();
        plano
            .contorno
            .iter()
            .map(|&(x, y)| {
                let d = y / s;
                [
                    plano.origem[0] + x * plano.eixo_x[0] + d * nx,
                    plano.origem[1] + x * plano.eixo_x[1] + d * ny,
                    d * incl,
                ]
            })
            .collect()
    }

    /// R9 (revisão do PR 144): o canto do beiral (-600, -600, -180) é o mesmo nas duas águas que se
    /// encontram nele (sul e oeste, de 4 águas). Cada água tem de conter o ponto; não basta uma só.
    #[test]
    fn r9_canto_do_beiral_e_o_mesmo_nas_duas_aguas_vizinhas() {
        let cob = cobertura_com_aguas(&[0, 1, 2, 3]);
        for indice in [0, 3] {
            let vs = vertices_no_mundo(&cob, indice);
            assert!(
                vs.iter().any(|v| (v[0] + 600.0).abs() < 0.01
                    && (v[1] + 600.0).abs() < 0.01
                    && (v[2] + 180.0).abs() < 0.01),
                "a água {indice} não tem o canto do beiral (-600, -600, -180): {vs:?}"
            );
        }
    }

    /// R1: telhado de 2 águas com empenas (leste e oeste sem água): a água sul não sai da faixa x em
    /// [0, 8000] e tem os cantos de empena do beiral na normal, (0, -600) e (8000, -600).
    #[test]
    fn r1_duas_aguas_com_empena_nao_sai_da_faixa_da_empena() {
        let cob = cobertura_com_aguas(&[0, 2]);
        let vs = vertices_no_mundo(&cob, 0);
        assert!(
            vs.iter().all(|v| v[0] > -0.01 && v[0] < 8_000.01),
            "a água sul sai da faixa da empena: {vs:?}"
        );
        for (x, y) in [(0.0, -600.0), (8_000.0, -600.0)] {
            assert!(
                vs.iter()
                    .any(|v| (v[0] - x).abs() < 0.01 && (v[1] - y).abs() < 0.01),
                "a água sul não tem o canto ({x}, {y}): {vs:?}"
            );
        }
    }

    /// Retângulo de 8000 x 6000 com beiral de 600 mm e uma água por par (aresta baixa, caimento).
    fn cobertura_com_caimentos(aguas: &[(usize, Option<f64>)]) -> Cobertura {
        Cobertura {
            aguas: aguas
                .iter()
                .map(|&(i, caimento)| modelo::Agua {
                    aresta_baixa: (i, (i + 1) % 4),
                    caimento,
                })
                .collect(),
            ..cobertura_com_aguas(&[])
        }
    }

    /// Decisão do Felipe (21/12/2026): a água A DEFINIR sai inclinada com a média dos caimentos
    /// definidos. Sul a 30% e norte A DEFINIR: a norte usa 30%, então a normal não é vertical e a
    /// altura máxima dela, na divisa em y = 3000, é 30% de 3000 mm, 900 mm. Antes, saía plana (0).
    #[test]
    fn agua_a_definir_sai_inclinada_com_a_media_no_ifc() {
        let cob = cobertura_com_caimentos(&[(0, Some(30.0)), (2, None)]);
        let plano = plano_da_agua(&cob, 1, (0.0, 0.0)).expect("plano da água A DEFINIR");
        let s = (1.0 + 0.3 * 0.3_f64).sqrt();
        assert!(
            (plano.normal[2] - 1.0 / s).abs() < 1e-9,
            "a normal da água A DEFINIR devia ser inclinada: {:?}",
            plano.normal
        );
        let vs = vertices_no_mundo(&cob, 1);
        let zmax = vs.iter().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (zmax - 900.0).abs() < 0.01,
            "altura máxima da água A DEFINIR: {zmax}"
        );
    }

    /// Sem nenhum caimento definido, a média não existe: as duas águas saem planas, como antes.
    #[test]
    fn sem_caimento_definido_as_aguas_saem_planas_no_ifc() {
        let cob = cobertura_com_caimentos(&[(0, None), (2, None)]);
        for indice in [0, 1] {
            let plano = plano_da_agua(&cob, indice, (0.0, 0.0)).expect("plano da água");
            assert!(
                (plano.normal[2] - 1.0).abs() < 1e-9,
                "água {indice} devia ser plana: {:?}",
                plano.normal
            );
            let vs = vertices_no_mundo(&cob, indice);
            assert!(
                vs.iter().all(|v| v[2].abs() < 1e-9),
                "água {indice} sem caimento definido não devia ter altura: {vs:?}"
            );
        }
    }
}
