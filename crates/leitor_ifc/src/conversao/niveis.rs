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
//!   pavimento sem seguinte leva 2.800 mm, com aviso (IR003).
//! - Ordem: pela elevação (e pelo nome, e pelo número do registro, para o resultado ser o mesmo
//!   em qualquer máquina).

use modelo::{COORDENADA_MAXIMA, Id, Nivel};

use super::contexto::{Contexto, Desfecho};
use super::geom::TOLERANCIA_ELEVACAO_MM;
use super::tipos::PE_DIREITO_DO_ULTIMO_NIVEL_MM;
use crate::erro::Erro;

/// Um pavimento lido, com o Id e o objeto prontos.
#[derive(Debug, Clone)]
pub(super) struct NivelLido {
    /// Número do registro (`#n`) do `IfcBuildingStorey`.
    pub express: u32,
    pub id: Id<Nivel>,
    pub elevacao: f64,
    pub pe_direito: f64,
    pub nivel: Nivel,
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
            let pe_direito = match (b.pe_pset, elevacoes.get(proximo)) {
                (Some(pe), _) => pe,
                (None, Some(&c)) => {
                    let pe = c - b.elevacao;
                    if !cabe(pe) {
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
                    }
                    pe
                }
                (None, None) => {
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
}
