//! Pavimentos: `IfcBuildingStorey` vira `Nivel`.
//!
//! - Elevação: a cota Z do placement no mundo. Se o atributo `Elevation` diverge mais de 1 mm,
//!   vale o placement e há aviso (IR002).
//! - Pé-direito: o conjunto `Axiordos` com `PeDireito` (o nosso exportador grava assim, e é o
//!   valor do arquivo); sem ele, a distância até o próximo pavimento de elevação maior; o último
//!   pavimento sem seguinte leva 2.800 mm, com aviso (IR003).
//! - Ordem: pela elevação (e pelo nome, e pelo número do registro, para o resultado ser o mesmo
//!   em qualquer máquina).

use modelo::{Id, Nivel};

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

impl Contexto<'_> {
    /// Lê os pavimentos, em ordem de elevação. Os que não podem ser lidos (sem placement nem
    /// `Elevation`) ficam de fora com aviso e entram na contagem de ignorados.
    pub(super) fn ler_niveis(&mut self) -> Result<Vec<NivelLido>, Erro> {
        const TIPO: &str = "IFCBUILDINGSTOREY";
        struct Bruto {
            express: u32,
            guid: String,
            nome: String,
            elevacao: f64,
            pe_pset: Option<f64>,
        }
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
            let elevacao_atributo = e.get_float(9).map(|v| v * self.mm);
            let placement = e.get_ref(5).and_then(|p| self.placement_do_mundo(p).ok());
            let elevacao = match (placement, elevacao_atributo) {
                (Some(t), attr) => {
                    let cota = t.t[2];
                    if let Some(a) = attr
                        && (a - cota).abs() > TOLERANCIA_ELEVACAO_MM
                    {
                        self.aviso(
                                "IR002",
                                Some(&guid),
                                Some(&nome),
                                format!(
                                    "elevação do atributo ({a:.1} mm) diverge do placement ({cota:.1} mm) em mais de 1 mm: vale o placement"
                                ),
                            );
                    }
                    cota
                }
                (None, Some(a)) => a,
                (None, None) => {
                    self.contar(TIPO, Desfecho::Ignorado);
                    self.aviso(
                        "IR009",
                        Some(&guid),
                        Some(&nome),
                        "pavimento sem placement nem elevação: ignorado",
                    );
                    continue;
                }
            };
            let pe_pset = self
                .propriedade_numero(id, "Axiordos", "PeDireito")
                .map(|v| v * self.mm)
                .filter(|v| v.is_finite() && *v > 0.0);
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
        let elevacoes: Vec<f64> = brutos.iter().map(|b| b.elevacao).collect();
        let mut niveis = Vec::with_capacity(brutos.len());
        for (ordem, b) in brutos.into_iter().enumerate() {
            let proxima = elevacoes.iter().copied().find(|&c| c > b.elevacao);
            let pe_direito = match (b.pe_pset, proxima) {
                (Some(pe), _) => pe,
                (None, Some(c)) => c - b.elevacao,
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
                    ordem: ordem as u32,
                    etiquetas: Vec::new(),
                },
            });
        }
        Ok(niveis)
    }
}
