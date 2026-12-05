//! O que desenhar em cada passe: recorte pela pirâmide de visão (a caixa de cada objeto) e
//! escolha do nível de detalhe, sem tocar na GPU (por isso é testável sempre).
//!
//! # Layout
//!
//! O buffer de vértices do [`Renderizador`](crate::Renderizador) guarda os objetos um depois do
//! outro (3 vértices por triângulo, na ordem de [`crate::montagem::montar_vertices`]), então cada
//! objeto é um **intervalo** de vértices. [`LayoutDeMalhas`] guarda esses intervalos, a caixa de
//! cada objeto e (para os objetos pesados) os intervalos dos níveis simplificados, que ficam num
//! segundo buffer. Cenas com vidro desenham os triângulos opacos e os de vidro por listas de
//! índices (ver [`crate::realista::materiais::indices_opacos_e_vidro`]); o layout guarda também os
//! intervalos de cada objeto nessas listas.
//!
//! # Recorte
//!
//! [`Volume`] testa uma caixa contra os planos de um volume de recorte (a matriz
//! projeção · visão, relativa à origem dos vértices): a caixa só fica de fora se os **oito cantos**
//! estão fora do **mesmo** plano (o teste é linear no espaço de recorte e vale com `w` negativo).
//! É conservador (uma caixa que o volume só roça fica dentro) e leva uma margem de alguns pixels
//! para o deslocamento subpixel do acúmulo, de modo que **recortar não muda um único byte da
//! imagem**: o que sai da lista não teria nenhum fragmento. Os passes de sombra testam só os
//! planos laterais (um objeto fora deles não escreve em nenhum texel do mapa, qualquer que seja a
//! profundidade).
//!
//! Os intervalos vizinhos são **fundidos** num `draw` só: sem recorte e sem níveis, a lista de um
//! quadro é exatamente `0..n`, a chamada de antes.

use std::ops::Range;

use crate::cena::CenaVista;
use crate::matematica::{Caixa3, Mat4, V3, recortar};
use crate::realista::materiais::{CAPACIDADE, LIMIAR_VIDRO};
use crate::simplificacao::NiveisDaCena;

/// Onde um objeto está nos buffers.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetoNoLayout {
    /// Caixa no mundo.
    pub caixa: Caixa3,
    /// Vértices da malha completa no buffer principal.
    pub vertices: Range<u32>,
    /// Intervalo do objeto na lista de índices opacos (só cenas com vidro).
    pub opacos: Range<u32>,
    /// Intervalo do objeto na lista de índices de vidro (só cenas com vidro).
    pub vidro: Range<u32>,
    /// Vértices de cada nível (`[0]` = o nível 1, o mais fino) no buffer de níveis.
    pub niveis: Vec<Range<u32>>,
    /// Erro (mm) de cada nível, na mesma ordem.
    pub erros_mm: Vec<f64>,
}

/// Os intervalos de todos os objetos de uma cena.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutDeMalhas {
    pub objetos: Vec<ObjetoNoLayout>,
    /// Vértices do buffer principal.
    pub total_vertices: u32,
    /// Vértices do buffer de níveis.
    pub total_vertices_niveis: u32,
    /// Alguma aparência da cena é de vidro (os passes usam listas de índices).
    pub com_vidro: bool,
}

impl LayoutDeMalhas {
    /// Monta o layout da cena e dos níveis (se há). Os níveis já devem ter passado por
    /// [`NiveisDaCena::validar`] (aqui valem como estão).
    pub fn novo(cena: &CenaVista, niveis: Option<&NiveisDaCena>) -> Self {
        let vidro_de = |id: u32| {
            let id = id as usize;
            id > 0
                && id <= cena.aparencias.len().min(CAPACIDADE)
                && cena.aparencias[id - 1].transparencia > LIMIAR_VIDRO
        };
        let mut l = LayoutDeMalhas::default();
        let (mut base, mut opacos, mut vidro, mut base_niveis) = (0u32, 0u32, 0u32, 0u32);
        for (i, o) in cena.objetos.iter().enumerate() {
            let n = o.malha.triangulos.len() as u32;
            let n_vidro = (0..o.malha.triangulos.len())
                .filter(|t| vidro_de(o.malha.aparencia_do_triangulo(*t)))
                .count() as u32;
            l.com_vidro |= n_vidro > 0;
            let mut obj = ObjetoNoLayout {
                caixa: o.caixa,
                vertices: base..base + 3 * n,
                opacos: opacos..opacos + 3 * (n - n_vidro),
                vidro: vidro..vidro + 3 * n_vidro,
                niveis: Vec::new(),
                erros_mm: Vec::new(),
            };
            base += 3 * n;
            opacos += 3 * (n - n_vidro);
            vidro += 3 * n_vidro;
            if let Some(nv) = niveis
                .and_then(|v| v.por_objeto.get(i))
                .and_then(|n| n.as_ref())
            {
                for nivel in &nv.niveis {
                    let k = 3 * nivel.malha.triangulos.len() as u32;
                    obj.niveis.push(base_niveis..base_niveis + k);
                    obj.erros_mm.push(nivel.erro_mm);
                    base_niveis += k;
                }
            }
            l.objetos.push(obj);
        }
        l.total_vertices = base;
        l.total_vertices_niveis = base_niveis;
        l
    }

    /// Algum objeto tem níveis.
    pub fn tem_niveis(&self) -> bool {
        self.total_vertices_niveis > 0
    }

    /// Monta a lista de desenho de um passe: os objetos que `visivel` aceita, cada um no nível de
    /// `escolhas` (`0` = completo; `k` = nível `k`; faltando ou fora da faixa = completo).
    pub fn listar(&self, escolhas: &[u8], visivel: &dyn Fn(&Caixa3) -> bool) -> PlanoDeDesenho {
        let mut p = PlanoDeDesenho::default();
        for (i, o) in self.objetos.iter().enumerate() {
            if o.vertices.is_empty() && o.niveis.is_empty() {
                continue;
            }
            if !visivel(&o.caixa) {
                p.recortados += 1;
                continue;
            }
            let nivel = escolhas.get(i).copied().unwrap_or(0) as usize;
            p.objetos += 1;
            if nivel > 0
                && let Some(r) = o.niveis.get(nivel - 1)
            {
                juntar(&mut p.niveis, r.clone());
                p.vertices += r.end - r.start;
                p.com_nivel += 1;
                continue;
            }
            juntar(&mut p.completo, o.vertices.clone());
            juntar(&mut p.opacos, o.opacos.clone());
            juntar(&mut p.vidro, o.vidro.clone());
            p.vertices += o.vertices.end - o.vertices.start;
        }
        p
    }

    /// A lista de tudo, no nível completo, sem recorte.
    pub fn tudo(&self) -> PlanoDeDesenho {
        self.listar(&[], &|_| true)
    }
}

fn juntar(lista: &mut Vec<Range<u32>>, r: Range<u32>) {
    if r.is_empty() {
        return;
    }
    if let Some(ultimo) = lista.last_mut()
        && ultimo.end == r.start
    {
        ultimo.end = r.end;
        return;
    }
    lista.push(r);
}

/// O que um passe desenha, em intervalos fundidos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanoDeDesenho {
    /// Intervalos de vértices do buffer principal (cenas sem vidro; desenho sem índices).
    pub completo: Vec<Range<u32>>,
    /// Intervalos da lista de índices opacos (cenas com vidro).
    pub opacos: Vec<Range<u32>>,
    /// Intervalos da lista de índices de vidro.
    pub vidro: Vec<Range<u32>>,
    /// Intervalos de vértices do buffer de níveis.
    pub niveis: Vec<Range<u32>>,
    /// Objetos desenhados.
    pub objetos: u32,
    /// Objetos que o recorte tirou.
    pub recortados: u32,
    /// Objetos desenhados em nível simplificado.
    pub com_nivel: u32,
    /// Vértices (3 por triângulo) desenhados na malha completa e nos níveis (os de vidro e os
    /// índices opacos entram pela contagem de `completo`; em cenas com vidro use
    /// [`triangulos`](Self::triangulos)).
    pub vertices: u32,
}

impl PlanoDeDesenho {
    /// Triângulos desenhados.
    pub fn triangulos(&self) -> u32 {
        self.vertices / 3
    }

    /// Quantas chamadas de desenho (`draw` / `draw_indexed`) o plano faz, no buffer principal.
    pub fn chamadas(&self, com_vidro_na_cena: bool, so_vidro: bool) -> usize {
        let principal = if so_vidro {
            self.vidro.len()
        } else if com_vidro_na_cena {
            self.opacos.len()
        } else {
            self.completo.len()
        };
        principal + if so_vidro { 0 } else { self.niveis.len() }
    }
}

/// O que o último quadro desenhou na passada da câmera (para os testes e a bancada).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EstatisticasDeDesenho {
    /// Objetos desenhados.
    pub objetos: u32,
    /// Objetos que o recorte pela visão tirou.
    pub recortados: u32,
    /// Objetos desenhados em nível simplificado.
    pub com_nivel: u32,
    /// Triângulos desenhados (malha completa e níveis).
    pub triangulos: u32,
    /// Chamadas de desenho do passe principal da câmera.
    pub chamadas: u32,
}

impl PlanoDeDesenho {
    /// Resume o plano.
    pub fn estatisticas(&self, com_vidro_na_cena: bool) -> EstatisticasDeDesenho {
        EstatisticasDeDesenho {
            objetos: self.objetos,
            recortados: self.recortados,
            com_nivel: self.com_nivel,
            triangulos: self.triangulos(),
            chamadas: self.chamadas(com_vidro_na_cena, false) as u32,
        }
    }
}

/// Quais planos do volume de recorte testar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planos(u8);

impl Planos {
    pub const ESQUERDA: Planos = Planos(1);
    pub const DIREITA: Planos = Planos(2);
    pub const BAIXO: Planos = Planos(4);
    pub const CIMA: Planos = Planos(8);
    pub const PERTO: Planos = Planos(16);
    pub const LONGE: Planos = Planos(32);
    /// Os quatro laterais.
    pub const LATERAIS: Planos = Planos(15);
    /// Os seis.
    pub const TODOS: Planos = Planos(63);
    /// Laterais e o distante (o espelho tem plano próximo oblíquo, que não se testa aqui).
    pub const SEM_PERTO: Planos = Planos(47);

    fn tem(self, outro: Planos) -> bool {
        self.0 & outro.0 != 0
    }
}

/// Um volume de recorte: a matriz projeção · visão (relativa a `origem`) e os planos testados.
#[derive(Clone, Copy, Debug)]
pub struct Volume {
    matriz: Mat4,
    origem: V3,
    planos: Planos,
    /// Folga em coordenadas normalizadas (2 = a largura da imagem).
    margem: f64,
}

impl Volume {
    /// `margem_px`: folga, em pixels de uma imagem com o menor lado `lado_px`. O deslocamento
    /// subpixel do acúmulo move o volume até meio pixel; 2 pixels de margem cobrem com sobra.
    pub fn novo(matriz: &Mat4, origem: V3, planos: Planos, margem_px: f64, lado_px: u32) -> Self {
        Volume {
            matriz: *matriz,
            origem,
            planos,
            margem: 2.0 * margem_px / f64::from(lado_px.max(1)) + 1e-4,
        }
    }

    /// A caixa (do mundo) pode aparecer neste volume? `false` só quando certamente não.
    pub fn pode_ver(&self, caixa: &Caixa3) -> bool {
        if caixa.e_vazia() || caixa.min.iter().chain(&caixa.max).any(|c| !c.is_finite()) {
            return true;
        }
        let m = 1.0 + self.margem;
        let mut cantos = [[0.0; 4]; 8];
        for (k, c) in caixa.cantos().iter().enumerate() {
            let rel = [
                c[0] - self.origem[0],
                c[1] - self.origem[1],
                c[2] - self.origem[2],
            ];
            cantos[k] = recortar(&self.matriz, rel);
        }
        // Cada plano é `f(c) >= 0` dentro; fora = os oito com `f < 0`.
        let fora = |f: &dyn Fn(&[f64; 4]) -> f64| cantos.iter().all(|c| f(c) < 0.0);
        if self.planos.tem(Planos::ESQUERDA) && fora(&|c| c[0] + m * c[3]) {
            return false;
        }
        if self.planos.tem(Planos::DIREITA) && fora(&|c| -c[0] + m * c[3]) {
            return false;
        }
        if self.planos.tem(Planos::BAIXO) && fora(&|c| c[1] + m * c[3]) {
            return false;
        }
        if self.planos.tem(Planos::CIMA) && fora(&|c| -c[1] + m * c[3]) {
            return false;
        }
        // A profundidade não tem deslocamento subpixel: só uma folga mínima contra o arredondamento.
        if self.planos.tem(Planos::PERTO) && fora(&|c| c[2] + 1e-6 * c[3].abs()) {
            return false;
        }
        if self.planos.tem(Planos::LONGE) && fora(&|c| c[3] - c[2] + 1e-6 * c[3].abs()) {
            return false;
        }
        true
    }
}

/// O nível de cada objeto para a câmera, pelo erro projetado em pixels (ver
/// [`crate::simplificacao::escolher_nivel`]). `altura_px` é a altura da imagem inteira.
pub fn escolher_niveis(
    layout: &LayoutDeMalhas,
    camera: &crate::CameraVista,
    altura_px: u32,
    tolerancia_px: f64,
) -> Vec<u8> {
    layout
        .objetos
        .iter()
        .map(|o| {
            if o.niveis.is_empty() {
                return 0;
            }
            crate::simplificacao::escolher_nivel_por_erros(
                &o.erros_mm,
                &o.caixa,
                camera,
                altura_px,
                tolerancia_px,
            ) as u8
        })
        .collect()
}

#[cfg(test)]
mod testes;
