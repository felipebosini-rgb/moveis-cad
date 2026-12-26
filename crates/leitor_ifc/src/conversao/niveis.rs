//! Pavimentos: `IfcBuildingStorey` vira `Nivel`.
//!
//! - Elevação: a cota Z do placement no mundo, medida a partir do **zero do edifício** (o zero
//!   vertical do deslocamento, ver `geom::Deslocamento`). Se o atributo `Elevation` diverge mais de
//!   1 mm dessa cota, vale o placement e há aviso (IR002). Sem placement válido, vale o atributo, com
//!   aviso (IR016). Sem nenhum dos dois, o pavimento é ignorado (IR009).
//! - Elevação e pé-direito têm de ser finitos e até 1e9 mm. Fora disso, o pavimento é ignorado
//!   (IR016) e o que estiver nele vai para referência como "sem pavimento".
//! - Pé-direito: o conjunto `Axiordos` com `PeDireito` (o nosso exportador grava assim, e é o
//!   valor do arquivo); sem ele, a distância até o próximo pavimento de elevação maior; o último
//!   pavimento sem seguinte leva 2.800 mm, com aviso (IR003). Com `OpcoesDoRevit::pe_direito_na_faixa`, a
//!   distância só vale de 2 a 6 m: fora disso entram os 2.800 mm, com aviso (IR036), e eles e os do último
//!   pavimento ficam "a definir" (`NivelLido::pe_presumido`).
//! - Arquivo sem pavimento: com `OpcoesDoRevit::criar_pavimento_que_falta`, entra um só, na base mais baixa das
//!   paredes (IR037; ver `criar_pavimento`).
//! - Ordem: pela elevação (e pelo nome, e pelo número do registro, para o resultado ser o mesmo
//!   em qualquer máquina).

use ifc_lite_core::AttributeValue;
use modelo::{COORDENADA_MAXIMA, Id, Nivel};

use super::contexto::{Contexto, Desfecho, TIPOS_PAREDE, TIPOS_VAO};
use super::forma::cota_no_mundo;
use super::geom::{TOLERANCIA_ELEVACAO_MM, TOLERANCIA_MM};
use super::guid::{id_deterministico, id_do_guid};
use super::tipos::{
    PE_DIREITO_DO_ULTIMO_NIVEL_MM, PE_DIREITO_MAXIMO_DO_REVIT_MM, PE_DIREITO_MINIMO_DO_REVIT_MM,
};
use crate::erro::Erro;

/// Nome do pavimento criado quando o arquivo não tem nenhum.
const NOME_DO_PAVIMENTO_CRIADO: &str = "Pavimento criado na importação";
/// Número de registro do pavimento criado: `#0` não existe num arquivo STEP.
const REGISTRO_DO_PAVIMENTO_CRIADO: u32 = 0;
/// Estruturas que valem como o pavimento criado: o que elas contêm é dele.
const ESTRUTURAS_ACIMA_DO_PAVIMENTO: [&str; 4] =
    ["IFCPROJECT", "IFCSITE", "IFCBUILDING", "IFCBUILDINGSTOREY"];
/// Bytes das malhas lidas para achar a base mais baixa, no arquivo todo: sem o teto, um arquivo hostil faz a
/// mesma malha ser lida uma vez por elemento. O elemento que não cabe fica de fora da conta.
const BYTES_MAXIMOS_DAS_MALHAS_DA_BASE: usize = 64 * 1024 * 1024;

/// Um pavimento lido, com o Id e o objeto prontos.
#[derive(Debug, Clone)]
pub(super) struct NivelLido {
    /// Número do registro (`#n`) do `IfcBuildingStorey`.
    pub express: u32,
    pub id: Id<Nivel>,
    pub elevacao: f64,
    pub pe_direito: f64,
    /// O pé-direito são os 2.800 mm, e a pessoa tem de definir (só com `OpcoesDoRevit::pe_direito_na_faixa`):
    /// a distância até o próximo pavimento, que não serviu, ou `None` se não há próximo.
    pub pe_presumido: Option<Option<f64>>,
    pub nivel: Nivel,
}

/// Se a distância entre dois pavimentos pode ser um pé-direito: de 2 a 6 m, com os limites (e 0,1 mm de folga).
pub(super) fn plausivel(pe: f64) -> bool {
    (PE_DIREITO_MINIMO_DO_REVIT_MM - TOLERANCIA_MM..=PE_DIREITO_MAXIMO_DO_REVIT_MM + TOLERANCIA_MM)
        .contains(&pe)
}

/// Se um número de cota ou de medida de pavimento é finito e cabe no limite do modelo.
fn cabe(v: f64) -> bool {
    v.is_finite() && v.abs() <= COORDENADA_MAXIMA
}

/// Um pavimento com elevação conferida, antes da ordem e do pé-direito derivado.
struct Bruto {
    express: u32,
    guid: String,
    nome: String,
    elevacao: f64,
    pe_pset: Option<f64>,
}

impl Contexto<'_> {
    /// Lê os pavimentos, em ordem de elevação. Os que não podem ser lidos (sem elevação válida, ou
    /// com pé-direito inválido) ficam de fora com aviso e entram na contagem de ignorados.
    pub(super) fn ler_niveis(&mut self) -> Result<Vec<NivelLido>, Erro> {
        const TIPO: &str = "IFCBUILDINGSTOREY";
        let mut brutos: Vec<Bruto> = Vec::new();
        for id in self.ids_do_tipo(TIPO) {
            self.conferir_tempo()?;
            let Some(e) = self.decodificar(id) else {
                self.contar(TIPO, Desfecho::Ignorado);
                self.aviso(
                    "IR009",
                    None,
                    None,
                    format!("pavimento #{id} ilegível: ignorado"),
                );
                continue;
            };
            let guid = e.get_string(0).unwrap_or("").to_string();
            let nome = e
                .get_string(2)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| e.get_string(7).filter(|s| !s.trim().is_empty()))
                .unwrap_or("Nível sem nome")
                .to_string();

            // Cota do placement (no mundo, já sem a altitude do zero do edifício).
            let mut falha_do_placement: Option<String> = None;
            let cota = match e.get_ref(5).map(|p| self.placement_do_mundo(p)) {
                Some(Ok(t)) if cabe(t.t[2]) => Some(t.t[2]),
                Some(Ok(t)) => {
                    falha_do_placement = Some(format!(
                        "cota {:.1} mm não é finita ou passa de 1.000 km",
                        t.t[2]
                    ));
                    None
                }
                Some(Err(motivo)) => {
                    falha_do_placement = Some(motivo.to_string());
                    None
                }
                None => None,
            };

            let atributo = match e.get_float(9).map(|v| v * self.mm) {
                Some(a) if cabe(a) => Some(a),
                Some(a) => {
                    self.aviso(
                        "IR016",
                        Some(&guid),
                        Some(&nome),
                        format!("atributo Elevation inválido ({a}): não é usado"),
                    );
                    None
                }
                None => None,
            };

            let elevacao = match (cota, atributo) {
                (Some(c), a) => {
                    if let Some(a) = a
                        && (a - c).abs() > TOLERANCIA_ELEVACAO_MM
                    {
                        self.aviso(
                            "IR002",
                            Some(&guid),
                            Some(&nome),
                            format!(
                                "elevação do atributo ({a:.1} mm) diverge da cota do placement ({c:.1} mm, a partir do zero do edifício) em mais de 1 mm: vale o placement"
                            ),
                        );
                    }
                    c
                }
                (None, Some(a)) => {
                    // Sem placement válido (ou sem placement nenhum), vale o atributo, com aviso.
                    let texto = match &falha_do_placement {
                        Some(falha) => format!(
                            "placement do pavimento não serve ({falha}): usada a elevação do atributo"
                        ),
                        None => "pavimento sem placement: usada a elevação do atributo".to_string(),
                    };
                    self.aviso("IR016", Some(&guid), Some(&nome), texto);
                    a
                }
                (None, None) => {
                    self.contar(TIPO, Desfecho::Ignorado);
                    match falha_do_placement {
                        Some(falha) => self.aviso(
                            "IR016",
                            Some(&guid),
                            Some(&nome),
                            format!(
                                "placement do pavimento não serve ({falha}) e não há elevação válida: pavimento ignorado"
                            ),
                        ),
                        None => self.aviso(
                            "IR009",
                            Some(&guid),
                            Some(&nome),
                            "pavimento sem placement nem elevação válida: ignorado",
                        ),
                    }
                    continue;
                }
            };

            let pe_pset = match self.propriedade_numero(id, "Axiordos", "PeDireito") {
                None => None,
                Some(v) => {
                    let mm = v * self.mm;
                    if mm.is_finite() && mm > 0.0 && mm <= COORDENADA_MAXIMA {
                        Some(mm)
                    } else {
                        self.contar(TIPO, Desfecho::Ignorado);
                        self.aviso(
                            "IR016",
                            Some(&guid),
                            Some(&nome),
                            format!("pé-direito Axiordos.PeDireito inválido ({mm} mm): pavimento ignorado"),
                        );
                        continue;
                    }
                }
            };
            brutos.push(Bruto {
                express: id,
                guid,
                nome,
                elevacao,
                pe_pset,
            });
        }
        brutos.sort_by(|a, b| {
            a.elevacao
                .total_cmp(&b.elevacao)
                .then_with(|| a.nome.cmp(&b.nome))
                .then_with(|| a.express.cmp(&b.express))
        });

        // Pé-direito derivado: a distância até o próximo pavimento de elevação maior. As elevações
        // já estão em ordem, então o "próximo" anda com um índice só (uma passada, sem busca).
        let elevacoes: Vec<f64> = brutos.iter().map(|b| b.elevacao).collect();
        let n = elevacoes.len();
        let mut proximo = 0;
        let mut niveis: Vec<NivelLido> = Vec::with_capacity(n);
        for (i, b) in brutos.into_iter().enumerate() {
            self.conferir_tempo()?;
            while proximo < n && elevacoes[proximo] <= elevacoes[i] {
                proximo += 1;
            }
            let so_na_faixa = self.opcoes.revit.pe_direito_na_faixa;
            let mut pe_presumido = None;
            let pe_direito = match (b.pe_pset, elevacoes.get(proximo)) {
                (Some(pe), _) => pe,
                (None, Some(&c)) => {
                    let pe = c - b.elevacao;
                    if so_na_faixa && !plausivel(pe) {
                        self.aviso(
                            "IR036",
                            Some(&b.guid),
                            Some(&b.nome),
                            format!(
                                "a distância até o próximo pavimento ({pe:.0} mm) não serve de pé-direito: entraram {PE_DIREITO_DO_ULTIMO_NIVEL_MM:.0} mm, a definir"
                            ),
                        );
                        pe_presumido = Some(Some(pe));
                        PE_DIREITO_DO_ULTIMO_NIVEL_MM
                    } else if !cabe(pe) {
                        self.contar(TIPO, Desfecho::Ignorado);
                        self.aviso(
                            "IR016",
                            Some(&b.guid),
                            Some(&b.nome),
                            format!(
                                "distância até o próximo pavimento inválida ({pe:.1} mm): pavimento ignorado"
                            ),
                        );
                        continue;
                    } else {
                        pe
                    }
                }
                (None, None) => {
                    pe_presumido = so_na_faixa.then_some(None);
                    self.aviso(
                        "IR003",
                        Some(&b.guid),
                        Some(&b.nome),
                        format!(
                            "último pavimento sem o seguinte: pé-direito de {PE_DIREITO_DO_ULTIMO_NIVEL_MM:.0} mm"
                        ),
                    );
                    PE_DIREITO_DO_ULTIMO_NIVEL_MM
                }
            };
            let id = self.id_novo_ou_do_guid::<Nivel>(b.express, &b.guid, Some(&b.nome));
            self.contar(TIPO, Desfecho::Nativo);
            niveis.push(NivelLido {
                express: b.express,
                id,
                elevacao: b.elevacao,
                pe_direito,
                pe_presumido,
                nivel: Nivel {
                    nome: b.nome,
                    elevacao: b.elevacao,
                    pe_direito,
                    ordem: niveis.len() as u32,
                    etiquetas: Vec::new(),
                },
            });
        }
        Ok(niveis)
    }

    /// O pavimento único do arquivo que não tem nenhum: na base mais baixa das paredes; sem parede, na dos outros
    /// elementos; sem nada, no zero. Devolve também os registros que valem como ele: o projeto, o terreno, o
    /// prédio e o próprio, que passa a conter o elemento solto.
    ///
    /// O Id sai do GlobalId do projeto do arquivo: trazer o arquivo de novo não cria outro. O `IR037` diz a cota e
    /// quantas paredes estão nela: uma parede perdida muito abaixo leva o pavimento junto, e tem de aparecer.
    pub(super) fn criar_pavimento(&mut self) -> Result<(NivelLido, Vec<u32>), Erro> {
        let mut estruturas = vec![REGISTRO_DO_PAVIMENTO_CRIADO];
        let mut chave = None;
        for tipo in ESTRUTURAS_ACIMA_DO_PAVIMENTO {
            for id in self.ids_do_tipo(tipo) {
                self.conferir_tempo()?;
                estruturas.push(id);
                let guid = || Some(self.decodificar(id)?.get_string(0)?.to_string());
                chave = chave.or_else(|| guid().filter(|g| id_do_guid::<Nivel>(g).is_some()));
            }
        }
        let (mut paredes, mut outros): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
        let produtos: Vec<u32> = self
            .produtos
            .iter()
            .map(|&i| self.registros[i].id)
            .collect();
        for id in produtos {
            let tipo = self.tipo_de(id).unwrap_or_default();
            let tipo = tipo.as_str();
            if TIPOS_PAREDE.contains(&tipo) {
                paredes.push(id);
            } else if !TIPOS_VAO.contains(&tipo) && !ESTRUTURAS_ACIMA_DO_PAVIMENTO.contains(&tipo) {
                outros.push(id);
            } else {
                continue;
            }
            let relacoes = &mut self.relacoes;
            if !relacoes.agregado_em.contains_key(&id) {
                relacoes
                    .contido_em
                    .entry(id)
                    .or_insert(REGISTRO_DO_PAVIMENTO_CRIADO);
            }
        }

        let mut restam = BYTES_MAXIMOS_DAS_MALHAS_DA_BASE;
        let mut elevacao = 0.0;
        let mut origem = "não há elemento com que medir".to_string();
        for (ids, tipo) in [(paredes, "das paredes"), (outros, "dos elementos")] {
            let mut bases: Vec<f64> = Vec::new();
            for id in &ids {
                self.conferir_tempo()?;
                bases.extend(self.base_do_elemento(*id, &mut restam));
            }
            let Some(menor) = bases.iter().copied().min_by(f64::total_cmp) else {
                continue;
            };
            let nela = bases
                .iter()
                .filter(|b| (**b - menor).abs() <= TOLERANCIA_ELEVACAO_MM)
                .count();
            elevacao = menor;
            origem = format!(
                "a base mais baixa {tipo}: {nela} de {} têm a base nela",
                ids.len()
            );
            break;
        }
        self.aviso(
            "IR037",
            None,
            None,
            format!(
                "o arquivo não tem pavimento: entrou um só, na cota {elevacao:.0} mm ({origem}), com o pé-direito de {PE_DIREITO_DO_ULTIMO_NIVEL_MM:.0} mm. Confira a cota"
            ),
        );
        let pe_direito = PE_DIREITO_DO_ULTIMO_NIVEL_MM;
        let nivel = NivelLido {
            express: REGISTRO_DO_PAVIMENTO_CRIADO,
            id: id_deterministico(&format!("pavimento-criado#{}", chave.unwrap_or_default())),
            elevacao,
            pe_direito,
            pe_presumido: self.opcoes.revit.pe_direito_na_faixa.then_some(None),
            nivel: Nivel {
                nome: NOME_DO_PAVIMENTO_CRIADO.to_string(),
                elevacao,
                pe_direito,
                ordem: 0,
                etiquetas: Vec::new(),
            },
        };
        Ok((nivel, estruturas))
    }

    /// A cota mais baixa do corpo do elemento, em mm. `None` se algum item dele não é extrusão nem malha lida.
    fn base_do_elemento(&mut self, id: u32, restam: &mut usize) -> Option<f64> {
        let e = self.decodificar(id)?;
        let m = self.placement_do_mundo(e.get_ref(5)?).ok()?;
        let mut base = f64::INFINITY;
        for item in self.itens_da_representacao(&e, "Body").ok()?? {
            // A mesma conta da parede nativa (`ler_geometria_da_parede`), para a base dar no piso exato.
            if let Ok(x) = self.extrusao(item) {
                base = base
                    .min(cota_no_mundo(&m, x.z))
                    .min(cota_no_mundo(&m, x.z_topo()));
            } else if let Ok(x) = self.extrusao_livre(item) {
                for p in x.pontos {
                    let q = [0, 1, 2].map(|k| p[k] + x.direcao[k] * x.profundidade);
                    base = base.min(m.aplicar(p)[2]).min(m.aplicar(q)[2]);
                }
            } else {
                for p in self.pontos_da_malha(item, restam)? {
                    base = base.min(m.aplicar(p)[2]);
                }
            }
        }
        cabe(base).then_some(base)
    }

    /// Os pontos de uma malha de faces, em mm. `None` se o item não é uma, se um ponto não é número ou se a lista
    /// passa dos `restam` bytes.
    fn pontos_da_malha(&self, item: u32, restam: &mut usize) -> Option<Vec<[f64; 3]>> {
        let tipo = self.tipo_de(item)?;
        if !matches!(
            tipo.as_str(),
            "IFCTRIANGULATEDFACESET" | "IFCPOLYGONALFACESET"
        ) {
            return None;
        }
        let lista = self.decodificar(item)?.get_ref(0)?;
        *restam = restam.checked_sub(self.tamanho_do_registro(lista))?;
        let lista = self.decodificar(lista)?;
        let ponto = |v: &AttributeValue| {
            let c = v.as_list()?;
            let k = |i: usize| Some(c.get(i)?.as_float()? * self.mm);
            Some([k(0)?, k(1)?, k(2)?])
        };
        lista.get_list(0)?.iter().map(ponto).collect()
    }
}
