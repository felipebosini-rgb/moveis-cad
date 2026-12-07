//! Blocos, espaço do modelo, folhas (layouts) e janelas do papel.

use std::collections::{HashMap, HashSet};

use acadrust::entities::Viewport;
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use modelo::{Bloco, Entidade2D, Folha, Forma2D, Id, Janela, Vetor3D};

use super::{Ctx, graus, v3};

fn comeca_com_ci(nome: &str, prefixo: &str) -> bool {
    nome.get(..prefixo.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefixo))
}

/// Folha achada no DWG: o `Layout`, ainda sem as entidades.
struct FolhaLida {
    nome: String,
    ordem: i32,
    bloco: Handle,
}

impl Ctx<'_> {
    /// Definições de bloco e o espaço do modelo.
    pub(super) fn blocos_e_modelo(&mut self) {
        let doc = self.doc;
        for registro in doc.block_records.iter() {
            let nome = registro.name.as_str();
            if comeca_com_ci(nome, "*Model_Space") {
                let mut lista = self.converter_lista(&registro.entity_handles);
                self.sem_janelas(&mut lista);
                self.saida.modelo.extend(lista);
                continue;
            }
            if comeca_com_ci(nome, "*Paper_Space") {
                continue;
            }
            if registro.flags.is_xref
                || registro.flags.is_xref_overlay
                || registro.flags.is_external
                || nome.is_empty()
                || self.saida.bloco(nome).is_some()
            {
                if !nome.is_empty() {
                    self.avisar(format!(
                        "Bloco {nome} não lido (referência externa ou nome repetido)."
                    ));
                }
                continue;
            }
            let mut entidades = self.converter_lista(&registro.entity_handles);
            self.sem_janelas(&mut entidades);
            let ponto_base = self.ponto_base_do_bloco(nome, &registro.base_point);
            self.saida.blocos.push(Bloco {
                nome: nome.to_owned(),
                descricao: registro.description.clone(),
                ponto_base,
                anonimo: registro.flags.anonymous,
                entidades,
            });
        }
    }

    /// Ponto base do bloco; não finito vira a origem, com aviso (o documento não aceita número
    /// não finito).
    fn ponto_base_do_bloco(&mut self, nome: &str, p: &acadrust::types::Vector3) -> Vetor3D {
        if p.x.is_finite() && p.y.is_finite() && p.z.is_finite() {
            return v3(p);
        }
        self.avisar(format!(
            "Bloco {nome}: ponto base com número inválido; usada a origem."
        ));
        Vetor3D::novo(0.0, 0.0, 0.0)
    }

    /// Janela só vale no papel: fora dele é descartada e contada.
    fn sem_janelas(&mut self, lista: &mut Vec<Entidade2D>) {
        let antes = lista.len();
        lista.retain(|e| !matches!(e.forma, Forma2D::Janela(_)));
        for _ in lista.len()..antes {
            self.ignorar("VIEWPORT fora do papel");
        }
    }

    /// Folhas do papel, na ordem das abas.
    pub(super) fn folhas(&mut self) {
        let doc = self.doc;
        let mut lidas: Vec<FolhaLida> = doc
            .objects
            .values()
            .filter_map(|objeto| match objeto {
                ObjectType::Layout(l) => Some(FolhaLida {
                    nome: l.name.clone(),
                    ordem: i32::from(l.tab_order),
                    bloco: l.block_record,
                }),
                _ => None,
            })
            .collect();
        // Estável e determinístico: a ordem da aba e, no empate, o handle do bloco.
        lidas.sort_by_key(|f| (f.ordem, f.bloco));
        let mut usados: HashSet<Handle> = HashSet::new();
        let mut ativa: Option<usize> = None;
        for lida in lidas {
            let Some(registro) = self.registro_por_handle.get(&lida.bloco).copied() else {
                self.avisar(format!(
                    "Folha (LAYOUT) \"{}\" sem bloco do papel achado no arquivo: não lida.",
                    lida.nome
                ));
                continue;
            };
            if comeca_com_ci(&registro.name, "*Model_Space") {
                continue;
            }
            if !usados.insert(registro.handle) {
                continue;
            }
            let mut folha = Folha::nova(lida.nome);
            folha.ordem = lida.ordem;
            folha.entidades = self.converter_lista(&registro.entity_handles);
            self.resolver_janelas(&mut folha.entidades);
            self.saida.folhas.push(folha);
            if registro.name.eq_ignore_ascii_case("*Paper_Space") {
                ativa = Some(self.saida.folhas.len() - 1);
            }
        }
        // Espaço do papel sem LAYOUT (arquivo antigo): as entidades vão para uma folha.
        for registro in doc.block_records.iter() {
            if !comeca_com_ci(&registro.name, "*Paper_Space") || usados.contains(&registro.handle) {
                continue;
            }
            let mut entidades = self.converter_lista(&registro.entity_handles);
            if entidades.is_empty() {
                continue;
            }
            self.resolver_janelas(&mut entidades);
            let principal = registro.name.eq_ignore_ascii_case("*Paper_Space");
            let mut folha = if principal {
                Folha::nova("Layout1")
            } else {
                Folha::nova(format!("Folha {}", registro.name.to_uppercase()))
            };
            folha.entidades = entidades;
            folha.ordem = self.saida.folhas.len() as i32 + 1;
            let nome = folha.nome.clone();
            self.saida.folhas.push(folha);
            if principal {
                ativa = Some(self.saida.folhas.len() - 1);
            }
            self.avisar(format!(
                "Entidades do espaço do papel sem folha (LAYOUT) no arquivo: ficaram na folha {nome}."
            ));
        }
        self.saida.folha_ativa = match ativa {
            Some(a) => Some(a),
            None if !self.saida.folhas.is_empty() => Some(0),
            None => None,
        };
        self.recortes.clear();
    }

    /// Janela do papel (VIEWPORT). O contorno de recorte é resolvido depois, quando a folha
    /// inteira já foi convertida.
    pub(super) fn janela(&mut self, v: &Viewport) -> Forma2D {
        let estado = match v.dxf_status {
            Some(s) => i32::from(s),
            None => match (v.is_on(), v.off_screen) {
                (false, _) => 0,
                (true, true) => -1,
                (true, false) => i32::from(v.id),
            },
        };
        let congeladas = v
            .frozen_layers
            .iter()
            .filter_map(|h| self.camada_por_handle.get(h).cloned())
            .collect();
        if !v.clip_boundary_handle.is_null() {
            self.recortes
                .push((v.common.handle, v.clip_boundary_handle));
        }
        Forma2D::Janela(Janela {
            centro: v3(&v.center),
            largura: v.width,
            altura: v.height,
            estado,
            numero: i32::from(v.id),
            centro_vista: Vetor3D::novo(v.view_center.x, v.view_center.y, 0.0),
            direcao: v3(&v.view_direction),
            alvo: v3(&v.view_target),
            altura_vista: v.view_height,
            giro: graus(v.twist_angle),
            grupos: Vec::new(),
            camadas_congeladas: congeladas,
            contorno: None,
            vista: None,
            travada: false,
        })
    }

    /// Liga cada janela ao contorno que a recorta, se ele é uma polilinha ou um círculo da
    /// mesma folha; senão a janela fica retangular e a conversão avisa.
    fn resolver_janelas(&mut self, entidades: &mut [Entidade2D]) {
        let pendentes = std::mem::take(&mut self.recortes);
        if pendentes.is_empty() {
            return;
        }
        // Posição de cada entidade da folha, montada uma vez (a busca linear por janela seria
        // quadrática).
        let posicoes: HashMap<Id<Entidade2D>, usize> = entidades
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        let mut avisar_recorte = false;
        for (handle_janela, handle_contorno) in pendentes {
            let Some(id_janela) = self.ids.get(&handle_janela).copied() else {
                continue;
            };
            let Some(posicao) = posicoes.get(&id_janela).copied() else {
                continue;
            };
            let contorno = self.ids.get(&handle_contorno).copied().filter(|id| {
                // Mesma regra de `cad2d::documento::contorno_valido`, sem a busca linear.
                posicoes.get(id).is_some_and(|p| {
                    matches!(
                        entidades[*p].forma,
                        Forma2D::Polilinha(_) | Forma2D::Circulo(_)
                    )
                })
            });
            if contorno.is_none() {
                avisar_recorte = true;
            }
            if let Forma2D::Janela(j) = &mut entidades[posicao].forma {
                j.contorno = contorno;
            }
        }
        if avisar_recorte {
            self.avisar(
                "Janela do papel recortada por um contorno que não é polilinha nem círculo da \
                 mesma folha: lida como retângulo, sem o recorte.",
            );
        }
    }
}
