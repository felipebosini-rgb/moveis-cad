//! Comparação de dois desenhos lidos pela `acadrust` (em geral o mesmo desenho gravado em DWG
//! e em DXF): mesmas contagens por tipo de entidade e mesmas coordenadas principais.
//!
//! Dentro de cada tipo, as entidades são casadas pelo handle quando os dois lados têm o mesmo;
//! as que sobram são casadas por ordem. Valores numéricos valem iguais até [`TOLERANCIA`].
//!
//! Tipos comparados em detalhe: linha (início e fim), círculo e arco (centro, raio e ângulos),
//! polilinha leve (vértices, bulge e fechamento), texto e mtext (posição e conteúdo), inserção
//! (posição, escala e nome do bloco), elipse, spline, ponto, hachura (número de laços) e cota
//! (ponto de definição, medida e, na linear, os dois pontos). Os demais tipos só entram na
//! contagem.

use std::collections::BTreeMap;

use acadrust::entities::{Dimension, Entity, EntityType};
use acadrust::{CadDocument, Handle};

/// Diferença máxima aceita entre dois números.
pub const TOLERANCIA: f64 = 0.001;

/// Resultado de uma comparação. Os lados são chamados `A` e `B`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comparacao {
    /// Entidades comparadas: por tipo, o maior das duas quantidades (a que sobra num lado
    /// conta como diferente).
    pub total_comparado: usize,
    /// Entidades casadas e iguais.
    pub iguais: usize,
    /// Quantas diferenças existem no total.
    pub total_diferencas: usize,
    /// As primeiras diferenças, em texto.
    pub diferencas: Vec<String>,
}

impl Comparacao {
    /// `true` quando não há nenhuma diferença.
    pub fn sao_iguais(&self) -> bool {
        self.total_diferencas == 0
    }
}

/// Dados de uma entidade que entram na comparação.
#[derive(Default)]
struct Assinatura {
    numeros: Vec<(String, f64)>,
    textos: Vec<(&'static str, String)>,
}

impl Assinatura {
    fn ponto(&mut self, nome: &str, x: f64, y: f64, z: f64) {
        self.numeros.push((format!("{nome}.x"), x));
        self.numeros.push((format!("{nome}.y"), y));
        self.numeros.push((format!("{nome}.z"), z));
    }

    fn numero(&mut self, nome: &str, valor: f64) {
        self.numeros.push((nome.to_string(), valor));
    }
}

fn assinatura(entidade: &EntityType) -> Assinatura {
    let mut s = Assinatura::default();
    match entidade {
        EntityType::Point(e) => s.ponto("posição", e.location.x, e.location.y, e.location.z),
        EntityType::Line(e) => {
            s.ponto("início", e.start.x, e.start.y, e.start.z);
            s.ponto("fim", e.end.x, e.end.y, e.end.z);
        }
        EntityType::Circle(e) => {
            s.ponto("centro", e.center.x, e.center.y, e.center.z);
            s.numero("raio", e.radius);
        }
        EntityType::Arc(e) => {
            s.ponto("centro", e.center.x, e.center.y, e.center.z);
            s.numero("raio", e.radius);
            s.numero("ângulo inicial", e.start_angle);
            s.numero("ângulo final", e.end_angle);
        }
        EntityType::Ellipse(e) => {
            s.ponto("centro", e.center.x, e.center.y, e.center.z);
            s.ponto("eixo maior", e.major_axis.x, e.major_axis.y, e.major_axis.z);
            s.numero("razão", e.minor_axis_ratio);
        }
        EntityType::LwPolyline(e) => {
            s.numero("vértices", e.vertices.len() as f64);
            s.numero("fechada", f64::from(u8::from(e.is_closed)));
            for (i, v) in e.vertices.iter().enumerate() {
                s.numero(&format!("v{i}.x"), v.location.x);
                s.numero(&format!("v{i}.y"), v.location.y);
                s.numero(&format!("v{i}.bulge"), v.bulge);
            }
        }
        EntityType::Text(e) => {
            s.ponto(
                "posição",
                e.insertion_point.x,
                e.insertion_point.y,
                e.insertion_point.z,
            );
            s.textos.push(("conteúdo", e.value.clone()));
        }
        EntityType::MText(e) => {
            s.ponto(
                "posição",
                e.insertion_point.x,
                e.insertion_point.y,
                e.insertion_point.z,
            );
            s.textos.push(("conteúdo", e.value.clone()));
        }
        EntityType::Insert(e) => {
            s.ponto(
                "posição",
                e.insert_point.x,
                e.insert_point.y,
                e.insert_point.z,
            );
            s.ponto("escala", e.x_scale(), e.y_scale(), e.z_scale());
            s.numero("rotação", e.rotation);
            s.numero("atributos", e.attributes.len() as f64);
            s.textos.push(("nome do bloco", e.block_name.clone()));
        }
        EntityType::Spline(e) => {
            s.numero("grau", f64::from(e.degree));
            s.numero("pontos de controle", e.control_points.len() as f64);
            for (i, p) in e.control_points.iter().enumerate() {
                s.ponto(&format!("c{i}"), p.x, p.y, p.z);
            }
        }
        EntityType::Hatch(e) => s.numero("laços", e.paths.len() as f64),
        EntityType::Dimension(e) => {
            let base = e.base();
            s.ponto(
                "definição",
                base.definition_point.x,
                base.definition_point.y,
                base.definition_point.z,
            );
            s.numero("medida", base.actual_measurement);
            if let Dimension::Linear(l) = e.as_ref() {
                s.ponto(
                    "primeiro ponto",
                    l.first_point.x,
                    l.first_point.y,
                    l.first_point.z,
                );
                s.ponto(
                    "segundo ponto",
                    l.second_point.x,
                    l.second_point.y,
                    l.second_point.z,
                );
            }
        }
        _ => {}
    }
    s
}

fn iguais(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= TOLERANCIA
}

/// Diferenças entre duas assinaturas. Com `anonimo`, o conteúdo de texto e o nome do bloco
/// (que vêm do desenho) nunca entram na mensagem.
fn diferencas_da_assinatura(a: &Assinatura, b: &Assinatura, anonimo: bool) -> Vec<String> {
    let mut saida = Vec::new();
    for ((nome, x), (_, y)) in a.numeros.iter().zip(&b.numeros) {
        if !iguais(*x, *y) {
            saida.push(format!("{nome}: {x} x {y}"));
        }
    }
    if a.numeros.len() != b.numeros.len() {
        saida.push(format!(
            "quantidade de valores: {} x {}",
            a.numeros.len(),
            b.numeros.len()
        ));
    }
    for ((nome, x), (_, y)) in a.textos.iter().zip(&b.textos) {
        if x != y {
            if anonimo {
                saida.push(format!("{nome}: diferente (conteúdo omitido)"));
            } else {
                saida.push(format!("{nome}: {x:?} x {y:?}"));
            }
        }
    }
    saida
}

type PorTipo<'a> = BTreeMap<&'static str, Vec<(Handle, &'a EntityType)>>;

fn agrupar(documento: &CadDocument) -> PorTipo<'_> {
    let mut grupos = PorTipo::new();
    for entidade in documento.entities() {
        grupos
            .entry(entidade.entity_type())
            .or_default()
            .push((entidade.common().handle, entidade));
    }
    grupos
}

/// Compara `a` com `b`. Guarda no máximo `max_diferencas` textos (o total real fica em
/// [`Comparacao::total_diferencas`]). Com `anonimo`, nenhum texto ou nome vindo do desenho
/// entra nas mensagens: use sempre que o desenho for de uma pessoa.
pub fn comparar(
    a: &CadDocument,
    b: &CadDocument,
    anonimo: bool,
    max_diferencas: usize,
) -> Comparacao {
    let mut resultado = Comparacao::default();
    let registrar = |resultado: &mut Comparacao, texto: String| {
        resultado.total_diferencas += 1;
        if resultado.diferencas.len() < max_diferencas {
            resultado.diferencas.push(texto);
        }
    };
    let (grupos_a, grupos_b) = (agrupar(a), agrupar(b));
    let vazio = Vec::new();
    let tipos: std::collections::BTreeSet<_> =
        grupos_a.keys().chain(grupos_b.keys()).copied().collect();
    for tipo in tipos {
        let lista_a = grupos_a.get(tipo).unwrap_or(&vazio);
        let lista_b = grupos_b.get(tipo).unwrap_or(&vazio);
        resultado.total_comparado += lista_a.len().max(lista_b.len());
        if lista_a.len() != lista_b.len() {
            registrar(
                &mut resultado,
                format!("{tipo}: quantidade {} x {}", lista_a.len(), lista_b.len()),
            );
        }
        // Casamento: primeiro por handle, depois por ordem entre as que sobraram.
        let mut usadas_b = vec![false; lista_b.len()];
        let mut pares: Vec<(usize, usize)> = Vec::new();
        let mut sem_par_a = Vec::new();
        for (i, (handle, _)) in lista_a.iter().enumerate() {
            let achado = lista_b
                .iter()
                .enumerate()
                .find(|(j, (h, _))| !usadas_b[*j] && h == handle && handle.value() != 0)
                .map(|(j, _)| j);
            match achado {
                Some(j) => {
                    usadas_b[j] = true;
                    pares.push((i, j));
                }
                None => sem_par_a.push(i),
            }
        }
        let mut livres_b = (0..lista_b.len()).filter(|j| !usadas_b[*j]);
        for i in sem_par_a {
            if let Some(j) = livres_b.next() {
                pares.push((i, j));
            }
        }
        pares.sort_unstable();
        for (i, j) in pares {
            let (ha, ea) = &lista_a[i];
            let (hb, eb) = &lista_b[j];
            let dif = diferencas_da_assinatura(&assinatura(ea), &assinatura(eb), anonimo);
            if dif.is_empty() {
                resultado.iguais += 1;
            } else {
                registrar(
                    &mut resultado,
                    format!(
                        "{tipo} (handle {:X} x {:X}): {}",
                        ha.value(),
                        hb.value(),
                        dif.join("; ")
                    ),
                );
            }
        }
    }
    resultado
}

#[cfg(test)]
mod testes {
    use super::*;
    use acadrust::entities::{Line, Text};
    use acadrust::types::{DxfVersion, Vector3};

    fn documento(fim_x: f64, texto: &str) -> CadDocument {
        let mut d = CadDocument::with_version(DxfVersion::AC1032);
        d.add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, fim_x, 0.0, 0.0,
        )))
        .unwrap();
        d.add_entity(EntityType::Text(Text::with_value(texto, Vector3::ZERO)))
            .unwrap();
        d
    }

    #[test]
    fn iguais_dentro_da_tolerancia() {
        let r = comparar(&documento(10.0, "a"), &documento(10.0005, "a"), true, 10);
        assert!(r.sao_iguais(), "{r:?}");
        assert_eq!((r.total_comparado, r.iguais), (2, 2));
    }

    #[test]
    fn diferenca_e_anonima() {
        let r = comparar(
            &documento(10.0, "segredo"),
            &documento(11.0, "outro"),
            true,
            10,
        );
        assert_eq!(r.total_diferencas, 2);
        let texto = r.diferencas.join("\n");
        assert!(texto.contains("fim.x"), "{texto}");
        assert!(
            !texto.contains("segredo") && !texto.contains("outro"),
            "{texto}"
        );
        let aberto = comparar(
            &documento(10.0, "segredo"),
            &documento(10.0, "outro"),
            false,
            10,
        );
        assert!(aberto.diferencas.join("\n").contains("segredo"));
    }

    #[test]
    fn limite_de_textos_nao_altera_o_total() {
        let r = comparar(&documento(10.0, "a"), &documento(99.0, "b"), true, 1);
        assert_eq!((r.total_diferencas, r.diferencas.len()), (2, 1));
    }
}
