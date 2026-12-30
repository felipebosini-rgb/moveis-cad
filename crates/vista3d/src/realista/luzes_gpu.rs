//! Os recursos de GPU das luzes: a tabela de luzes (`Rgba32Float`), as grades de regiões (`R32Uint`)
//! com a lista de índices (`R16Uint`) e o array de mapas de sombra dos spots (`Depth32Float`).
//! Tudo é textura lida com `textureLoad` (sem buffers de armazenamento), e é regravado a cada quadro:
//! são poucos KiB. Sem luzes, usa-se texturas vazias de 1 texel (o layout pede o recurso).

use bytemuck::cast_slice;

use crate::matematica::V3;

use super::luzes::{
    Agrupamento, LARGURA_LISTA, LUZES_POR_LINHA, LuzesPreparadas, MAX_LUZES_POR_REGIAO, SombraSpot,
};
use super::memoria::{BYTES_PROFUNDIDADE, BYTES_RGBA32F, bytes_de_textura};
use super::opcoes::QualidadeRealista;

/// Grades de regiões por quadro: a da câmera e uma por espelho planar.
pub const GRADES_MAXIMAS: usize = 1 + super::opcoes::ESPELHOS_MAXIMOS as usize;

/// Bytes por texel da grade (`R32Uint`) e da lista (`R16Uint`).
const BYTES_GRADE: u64 = 4;
const BYTES_LISTA: u64 = 2;

/// Bytes das texturas vazias (criadas uma vez): a tabela de 1024 x 1, a grade e a lista de 1 texel e
/// o array de 2 camadas de sombra de 1 texel.
pub const BYTES_LUZES_VAZIAS: u64 =
    1024 * BYTES_RGBA32F + BYTES_GRADE + BYTES_LISTA + 2 * BYTES_PROFUNDIDADE;

/// Linhas que a tabela de `n` luzes ocupa.
pub fn linhas_da_tabela(n: usize) -> u32 {
    n.div_ceil(LUZES_POR_LINHA).max(1) as u32
}

/// Linhas da textura de lista para `regioes` regiões (o máximo que elas podem guardar).
pub fn linhas_da_lista(regioes: u32) -> u32 {
    (u64::from(regioes) * MAX_LUZES_POR_REGIAO as u64)
        .div_ceil(u64::from(LARGURA_LISTA))
        .max(1) as u32
}

/// Memória de GPU das luzes de uma cena: `n` luzes, grade de `regioes_x × regioes_y` (uma por
/// vista, 1 ou 2 com o espelho) e `spots` mapas de sombra de `tamanho` texels.
pub fn bytes_das_luzes(
    n: usize,
    regioes: (u32, u32),
    grades: u32,
    spots: u32,
    tamanho_spot: u32,
) -> u64 {
    if n == 0 {
        return BYTES_LUZES_VAZIAS;
    }
    BYTES_LUZES_VAZIAS + bytes_das_luzes_ativas(n, regioes, grades, spots, tamanho_spot)
}

fn bytes_das_luzes_ativas(
    n: usize,
    regioes: (u32, u32),
    grades: u32,
    spots: u32,
    tamanho_spot: u32,
) -> u64 {
    let tabela = bytes_de_textura(
        (LUZES_POR_LINHA * 4) as u32,
        linhas_da_tabela(n),
        1,
        1,
        BYTES_RGBA32F,
    );
    let grade = bytes_de_textura(regioes.0, regioes.1, 1, 1, BYTES_GRADE)
        + bytes_de_textura(
            LARGURA_LISTA,
            linhas_da_lista(regioes.0 * regioes.1),
            1,
            1,
            BYTES_LISTA,
        );
    let sombras = if spots == 0 {
        0
    } else {
        bytes_de_textura(
            tamanho_spot,
            tamanho_spot,
            spots.max(2),
            1,
            BYTES_PROFUNDIDADE,
        )
    };
    tabela + u64::from(grades) * grade + sombras
}

struct Grade {
    regioes: (u32, u32),
    grade: wgpu::Texture,
    vista_grade: wgpu::TextureView,
    lista: wgpu::Texture,
    vista_lista: wgpu::TextureView,
}

struct Tabela {
    linhas: u32,
    textura: wgpu::Texture,
    vista: wgpu::TextureView,
}

struct SombraSpotGpu {
    tamanho: u32,
    camadas: u32,
    vista_array: wgpu::TextureView,
    vistas: Vec<wgpu::TextureView>,
    _textura: wgpu::Texture,
}

/// As texturas de 1 texel que valem quando não há luz.
struct Vazias {
    tabela: wgpu::TextureView,
    grade: wgpu::TextureView,
    lista: wgpu::TextureView,
    sombra: wgpu::TextureView,
}

/// As vistas que o passe principal liga ao shader.
pub struct VistasLuzes<'a> {
    pub tabela: &'a wgpu::TextureView,
    pub grade: &'a wgpu::TextureView,
    pub lista: &'a wgpu::TextureView,
    pub sombra: &'a wgpu::TextureView,
}

pub struct RecursosLuzes {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vazias: Vazias,
    tabela: Option<Tabela>,
    grades: [Option<Grade>; GRADES_MAXIMAS],
    sombra: Option<SombraSpotGpu>,
}

impl RecursosLuzes {
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let vazia = |nome: &str, formato, camadas: u32, lado: u32| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(nome),
                    size: wgpu::Extent3d {
                        width: lado,
                        height: 1,
                        depth_or_array_layers: camadas,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: formato,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(if camadas > 1 {
                        wgpu::TextureViewDimension::D2Array
                    } else {
                        wgpu::TextureViewDimension::D2
                    }),
                    ..Default::default()
                })
        };
        RecursosLuzes {
            device: device.clone(),
            queue: queue.clone(),
            vazias: Vazias {
                tabela: vazia(
                    "realista luzes vazia tabela",
                    wgpu::TextureFormat::Rgba32Float,
                    1,
                    1024,
                ),
                grade: vazia(
                    "realista luzes vazia grade",
                    wgpu::TextureFormat::R32Uint,
                    1,
                    1,
                ),
                lista: vazia(
                    "realista luzes vazia lista",
                    wgpu::TextureFormat::R16Uint,
                    1,
                    1,
                ),
                sombra: vazia(
                    "realista luzes vazia sombra",
                    wgpu::TextureFormat::Depth32Float,
                    2,
                    1,
                ),
            },
            tabela: None,
            grades: [None, None, None],
            sombra: None,
        }
    }

    /// Grava as luzes do quadro: a tabela, as grades (`agrupamentos`, uma por vista: a principal e,
    /// se há, a do espelho) e cria o array de sombras dos spots se preciso. Sem luzes, solta tudo.
    pub fn atualizar(
        &mut self,
        luzes: &LuzesPreparadas,
        origem: V3,
        sombras: &[SombraSpot],
        q: &QualidadeRealista,
        agrupamentos: &[&Agrupamento],
    ) {
        if luzes.luzes.is_empty() {
            self.tabela = None;
            self.grades = [None, None, None];
            self.sombra = None;
            return;
        }
        // Tabela.
        let linhas = linhas_da_tabela(luzes.luzes.len());
        if self.tabela.as_ref().is_none_or(|t| t.linhas != linhas) {
            let textura = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("realista luzes tabela"),
                size: wgpu::Extent3d {
                    width: (LUZES_POR_LINHA * 4) as u32,
                    height: linhas,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
            self.tabela = Some(Tabela {
                linhas,
                textura,
                vista,
            });
        }
        if let Some(t) = &self.tabela {
            self.queue.write_texture(
                t.textura.as_image_copy(),
                cast_slice(&luzes.texels(origem, sombras)),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some((LUZES_POR_LINHA * 4 * 16) as u32),
                    rows_per_image: Some(linhas),
                },
                wgpu::Extent3d {
                    width: (LUZES_POR_LINHA * 4) as u32,
                    height: linhas,
                    depth_or_array_layers: 1,
                },
            );
        }
        // Grades.
        for (i, ag) in agrupamentos.iter().enumerate().take(GRADES_MAXIMAS) {
            let regioes = (ag.regioes_x, ag.regioes_y);
            if self.grades[i].as_ref().is_none_or(|g| g.regioes != regioes) {
                self.grades[i] = Some(self.criar_grade(regioes));
            }
            let g = self.grades[i].as_ref().expect("grade criada");
            self.queue.write_texture(
                g.grade.as_image_copy(),
                cast_slice(&ag.grade),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(regioes.0 * 4),
                    rows_per_image: Some(regioes.1),
                },
                wgpu::Extent3d {
                    width: regioes.0,
                    height: regioes.1,
                    depth_or_array_layers: 1,
                },
            );
            // A lista, completada com zeros até uma linha inteira da textura.
            let linhas_lista = linhas_da_lista(regioes.0 * regioes.1);
            let mut lista = ag.lista.clone();
            let total = (LARGURA_LISTA * linhas_lista) as usize;
            lista.resize(total.max(lista.len()), 0);
            let linhas_usadas = (ag.lista.len() as u32).div_ceil(LARGURA_LISTA).max(1);
            self.queue.write_texture(
                g.lista.as_image_copy(),
                cast_slice(&lista[..(linhas_usadas * LARGURA_LISTA) as usize]),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(LARGURA_LISTA * 2),
                    rows_per_image: Some(linhas_usadas),
                },
                wgpu::Extent3d {
                    width: LARGURA_LISTA,
                    height: linhas_usadas,
                    depth_or_array_layers: 1,
                },
            );
        }
        for grade in self
            .grades
            .iter_mut()
            .skip(agrupamentos.len().min(GRADES_MAXIMAS))
        {
            *grade = None;
        }
        // Sombras dos spots.
        if sombras.is_empty() {
            self.sombra = None;
        } else {
            let camadas = (sombras.len() as u32).max(2);
            if self
                .sombra
                .as_ref()
                .is_none_or(|s| s.tamanho != q.tamanho_sombra_spot || s.camadas != camadas)
            {
                let textura = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("realista sombras spot"),
                    size: wgpu::Extent3d {
                        width: q.tamanho_sombra_spot,
                        height: q.tamanho_sombra_spot,
                        depth_or_array_layers: camadas,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Depth32Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let vista_array = textura.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                });
                let vistas = (0..camadas)
                    .map(|i| {
                        textura.create_view(&wgpu::TextureViewDescriptor {
                            dimension: Some(wgpu::TextureViewDimension::D2),
                            base_array_layer: i,
                            array_layer_count: Some(1),
                            ..Default::default()
                        })
                    })
                    .collect();
                self.sombra = Some(SombraSpotGpu {
                    tamanho: q.tamanho_sombra_spot,
                    camadas,
                    vista_array,
                    vistas,
                    _textura: textura,
                });
            }
        }
    }

    fn criar_grade(&self, regioes: (u32, u32)) -> Grade {
        let grade = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista luzes grade"),
            size: wgpu::Extent3d {
                width: regioes.0,
                height: regioes.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let lista = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realista luzes lista"),
            size: wgpu::Extent3d {
                width: LARGURA_LISTA,
                height: linhas_da_lista(regioes.0 * regioes.1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Grade {
            regioes,
            vista_grade: grade.create_view(&wgpu::TextureViewDescriptor::default()),
            vista_lista: lista.create_view(&wgpu::TextureViewDescriptor::default()),
            grade,
            lista,
        }
    }

    /// As vistas da grade `i` (0 da câmera, `1 + k` do espelho `k`).
    pub fn vistas(&self, i: usize) -> VistasLuzes<'_> {
        match (&self.tabela, self.grades.get(i).and_then(Option::as_ref)) {
            (Some(t), Some(g)) => VistasLuzes {
                tabela: &t.vista,
                grade: &g.vista_grade,
                lista: &g.vista_lista,
                sombra: self
                    .sombra
                    .as_ref()
                    .map_or(&self.vazias.sombra, |s| &s.vista_array),
            },
            _ => VistasLuzes {
                tabela: &self.vazias.tabela,
                grade: &self.vazias.grade,
                lista: &self.vazias.lista,
                sombra: &self.vazias.sombra,
            },
        }
    }

    /// As vistas de cada camada do array de sombras dos spots (para os passes de profundidade).
    pub fn camadas_de_sombra(&self) -> &[wgpu::TextureView] {
        self.sombra.as_ref().map_or(&[], |s| &s.vistas)
    }

    /// Memória alocada, em bytes.
    pub fn memoria(&self) -> u64 {
        let tabela = self.tabela.as_ref().map_or(0, |t| {
            bytes_de_textura((LUZES_POR_LINHA * 4) as u32, t.linhas, 1, 1, BYTES_RGBA32F)
        });
        let grades: u64 = self
            .grades
            .iter()
            .flatten()
            .map(|g| {
                bytes_de_textura(g.regioes.0, g.regioes.1, 1, 1, BYTES_GRADE)
                    + bytes_de_textura(
                        LARGURA_LISTA,
                        linhas_da_lista(g.regioes.0 * g.regioes.1),
                        1,
                        1,
                        BYTES_LISTA,
                    )
            })
            .sum();
        let sombra = self.sombra.as_ref().map_or(0, |s| {
            bytes_de_textura(s.tamanho, s.tamanho, s.camadas, 1, BYTES_PROFUNDIDADE)
        });
        BYTES_LUZES_VAZIAS + tabela + grades + sombra
    }
}
