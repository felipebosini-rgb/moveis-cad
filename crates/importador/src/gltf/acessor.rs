//! Leitura de acessores (inclusive esparsos) sobre o bloco BIN.
//!
//! Um [`Leitor`] é criado por acessor, depois de conferir (com aritmética conferida)
//! que todos os bytes que ele pode tocar existem. Ele não copia nem aloca nada
//! proporcional à contagem: os elementos são lidos um a um, sob demanda. Assim, um
//! `count` gigante (por exemplo 4 bilhões) só custa o que o chamador pedir, e o
//! chamador limita isso antes.

use super::erro::ErroGltf;
use super::json::{AcessorJson, EsparsoJson, Raiz, VisaoJson};
use std::cell::Cell;

/// Como cada bufferView é lido: direto do próprio buffer; já descomprimido (os bytes do
/// bufferView, que começam no primeiro elemento); ou não lido (comprimido, mas sem acessor lido
/// que o use: não é descomprimido, e nunca se lê o comprimido como se fosse o descomprimido).
#[derive(Debug)]
pub(super) enum Visao {
    Direta,
    Descomprimida(Vec<u8>),
    NaoLida,
}

/// Dados disponíveis para os acessores: o JSON e os bytes de cada buffer.
pub(super) struct Dados<'a> {
    pub raiz: &'a Raiz,
    /// Os bytes de cada buffer do arquivo, na ordem dele; `None` para o buffer que não
    /// tem dados (sem `uri` e sem bloco BIN do `.glb` para ele).
    pub buffers: Vec<Option<&'a [u8]>>,
    /// Por bufferView (na ordem do arquivo): como ele é lido (ver [`Visao`]).
    pub descomprimidas: &'a [Visao],
    /// Total de elementos esparsos que podem ser verificados em todas as aberturas de
    /// acessor. Sem isso, um arquivo com milhões de primitivas apontando para o mesmo
    /// acessor esparso enorme faria a verificação ser repetida sem fim.
    pub limite_esparso: usize,
    /// Quanto do limite acima já foi gasto.
    pub usado_esparso: Cell<usize>,
    /// Orçamento cumulativo de elementos de acessores SEM bufferView (que valem zero e
    /// não ocupam bytes no arquivo): é o tamanho do arquivo em bytes. Conta cada
    /// abertura, inclusive de um mesmo acessor por várias primitivas. Assim a memória
    /// que esses acessores podem pedir fica proporcional ao arquivo.
    pub limite_zeros: usize,
    /// Quanto do orçamento acima já foi gasto.
    pub usado_zeros: Cell<usize>,
}

/// Tipo do componente de um acessor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Componente {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
}

impl Componente {
    fn de_codigo(codigo: u32) -> Option<Self> {
        Some(match codigo {
            5120 => Self::I8,
            5121 => Self::U8,
            5122 => Self::I16,
            5123 => Self::U16,
            5124 => Self::I32,
            5125 => Self::U32,
            5126 => Self::F32,
            _ => return None,
        })
    }

    fn tamanho(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
        }
    }

    /// Converte os bytes (little-endian) de um componente. `None` se faltam bytes.
    fn converter(self, bytes: &[u8], normalizado: bool) -> Option<f64> {
        // Inteiros normalizados seguem a regra do glTF (`max(c/127, -1)`, `c/255`,
        // `max(c/32767, -1)`, `c/65535`); os não normalizados valem o próprio inteiro.
        // Os chamadores só pedem `normalizado` para inteiros de 8 e 16 bits.
        let v = match self {
            Self::I8 => {
                let v = f64::from(i8::from_le_bytes(bytes.try_into().ok()?));
                if normalizado {
                    (v / 127.0).max(-1.0)
                } else {
                    v
                }
            }
            Self::U8 => {
                let v = f64::from(u8::from_le_bytes(bytes.try_into().ok()?));
                if normalizado { v / 255.0 } else { v }
            }
            Self::I16 => {
                let v = f64::from(i16::from_le_bytes(bytes.try_into().ok()?));
                if normalizado {
                    (v / 32767.0).max(-1.0)
                } else {
                    v
                }
            }
            Self::U16 => {
                let v = f64::from(u16::from_le_bytes(bytes.try_into().ok()?));
                if normalizado { v / 65535.0 } else { v }
            }
            // O glTF não admite `normalized` em inteiros de 32 bits nem em f32.
            Self::I32 => f64::from(i32::from_le_bytes(bytes.try_into().ok()?)),
            Self::U32 => f64::from(u32::from_le_bytes(bytes.try_into().ok()?)),
            Self::F32 => f64::from(f32::from_le_bytes(bytes.try_into().ok()?)),
        };
        Some(v)
    }
}

/// Parte densa do acessor: `dados` começa no primeiro elemento e vai até o fim do
/// último; os elementos ficam a cada `passo` bytes.
struct Base<'a> {
    dados: &'a [u8],
    passo: usize,
}

/// Substituições do acessor esparso. As duas regiões já estão cortadas no tamanho exato.
struct Esparso<'a> {
    contagem: usize,
    indices: &'a [u8],
    tipo_indice: Componente,
    valores: &'a [u8],
}

/// Leitor de elementos de um acessor.
pub(super) struct Leitor<'a> {
    indice: usize,
    /// Número de elementos.
    pub contagem: usize,
    /// Componentes por elemento (1 a 4).
    pub componentes: usize,
    /// Tipo de cada componente.
    pub tipo: Componente,
    /// O acessor declara `normalized`.
    pub normalizado: bool,
    tamanho_elemento: usize,
    /// `None`: o acessor não tem `bufferView` (zeros).
    base: Option<Base<'a>>,
    esparso: Option<Esparso<'a>>,
}

impl<'a> Dados<'a> {
    /// Bytes do buffer `indice`, cortados em `byteLength`.
    fn buffer(&self, indice: usize) -> Result<&'a [u8], ErroGltf> {
        let buffer = self
            .raiz
            .buffers
            .get(indice)
            .ok_or(ErroGltf::IndiceForaDoIntervalo {
                o_que: "buffer",
                indice,
                total: self.raiz.buffers.len(),
            })?;
        let dados = match self.buffers.get(indice) {
            Some(Some(dados)) => *dados,
            _ => return Err(ErroGltf::BufferSemDados { buffer: indice }),
        };
        dados.get(..buffer.byte_length).ok_or_else(|| {
            ErroGltf::TamanhoInconsistente(format!(
                "o buffer {indice} declara {} bytes, mas os dados dele só têm {}",
                buffer.byte_length,
                dados.len()
            ))
        })
    }

    fn visao(&self, indice: usize) -> Result<&'a VisaoJson, ErroGltf> {
        self.raiz
            .buffer_views
            .get(indice)
            .ok_or(ErroGltf::IndiceForaDoIntervalo {
                o_que: "bufferView",
                indice,
                total: self.raiz.buffer_views.len(),
            })
    }

    /// Região `[deslocamento, deslocamento + tamanho)` de um bufferView, conferida
    /// contra o fim do bufferView e do buffer.
    fn regiao(
        &self,
        acessor: usize,
        visao: usize,
        deslocamento: usize,
        tamanho: Option<usize>,
        o_que: &str,
    ) -> Result<&'a [u8], ErroGltf> {
        let invalido = |motivo: String| ErroGltf::AcessorInvalido { acessor, motivo };
        let v = self.visao(visao)?;
        match self.descomprimidas.get(visao) {
            Some(Visao::Descomprimida(descomprimida)) => {
                // bufferView comprimido: os bytes já estão descomprimidos e começam no seu
                // primeiro elemento (o byteOffset do bufferView só localiza o reserva).
                let bytes: &'a [u8] = descomprimida;
                let inicio = deslocamento;
                let fim = match tamanho {
                    Some(t) => inicio.checked_add(t),
                    None => Some(bytes.len()),
                };
                return fim
                    .filter(|fim| *fim <= bytes.len())
                    .and_then(|fim| bytes.get(inicio..fim))
                    .ok_or_else(|| {
                        invalido(format!("{o_que} passa do fim do bufferView {visao}"))
                    });
            }
            Some(Visao::NaoLida) => {
                // Não deveria acontecer: o conjunto de bufferViews lidos cobre todo acessor
                // que o leitor abre. Nunca se lê o comprimido como se fosse o descomprimido.
                return Err(invalido(format!(
                    "o bufferView {visao} é comprimido e não foi descomprimido (uso interno)"
                )));
            }
            Some(Visao::Direta) | None => {}
        }
        let buffer = self.buffer(v.buffer)?;
        let fim_visao = v
            .byte_offset
            .checked_add(v.byte_length)
            .filter(|fim| *fim <= buffer.len())
            .ok_or_else(|| invalido(format!("o bufferView {visao} passa do fim do buffer")))?;
        let inicio = v
            .byte_offset
            .checked_add(deslocamento)
            .ok_or_else(|| invalido(format!("deslocamento de {o_que} grande demais")))?;
        let fim = match tamanho {
            Some(t) => inicio.checked_add(t),
            None => Some(fim_visao),
        };
        fim.filter(|fim| *fim <= fim_visao)
            .and_then(|fim| buffer.get(inicio..fim))
            .ok_or_else(|| invalido(format!("{o_que} passa do fim do bufferView {visao}")))
    }
}

impl<'a> Leitor<'a> {
    /// Abre o acessor `indice`, conferindo tudo o que a leitura dos elementos vai tocar.
    pub(super) fn abrir(dados: &Dados<'a>, indice: usize) -> Result<Self, ErroGltf> {
        let acessor = dados
            .raiz
            .accessors
            .get(indice)
            .ok_or(ErroGltf::IndiceForaDoIntervalo {
                o_que: "acessor",
                indice,
                total: dados.raiz.accessors.len(),
            })?;
        let invalido = |motivo: String| ErroGltf::AcessorInvalido {
            acessor: indice,
            motivo,
        };
        let tipo = Componente::de_codigo(acessor.component_type).ok_or_else(|| {
            invalido(format!(
                "tipo de componente {} desconhecido",
                acessor.component_type
            ))
        })?;
        let componentes = match acessor.tipo.as_str() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            outro => return Err(invalido(format!("tipo \"{outro}\" não é suportado"))),
        };
        let tamanho_elemento = componentes * tipo.tamanho();
        let contagem = acessor.count;

        let base = match acessor.buffer_view {
            Some(visao) => Some(Self::abrir_base(
                dados,
                indice,
                acessor,
                visao,
                tamanho_elemento,
            )?),
            None => None,
        };
        let esparso = match &acessor.sparse {
            Some(e) => Some(Self::abrir_esparso(
                dados,
                indice,
                e,
                contagem,
                tamanho_elemento,
            )?),
            None => None,
        };
        if acessor.buffer_view.is_none() {
            let gasto = dados.usado_zeros.get().saturating_add(contagem);
            if gasto > dados.limite_zeros {
                return Err(ErroGltf::LimiteExcedido {
                    limite: "o total de elementos de acessores sem bufferView (valem zero)",
                    valor: gasto as u64,
                    maximo: dados.limite_zeros as u64,
                });
            }
            dados.usado_zeros.set(gasto);
        }
        Ok(Self {
            indice,
            contagem,
            componentes,
            tipo,
            normalizado: acessor.normalized,
            tamanho_elemento,
            base,
            esparso,
        })
    }

    fn abrir_base(
        dados: &Dados<'a>,
        indice: usize,
        acessor: &AcessorJson,
        visao: usize,
        tamanho_elemento: usize,
    ) -> Result<Base<'a>, ErroGltf> {
        let invalido = |motivo: String| ErroGltf::AcessorInvalido {
            acessor: indice,
            motivo,
        };
        // O layout dos dados (descomprimidos ou não) é o do bufferView core: sem byteStride ali,
        // os elementos ficam juntos, e o byteStride da extensão só serve para decodificar.
        let v = dados.visao(visao)?;
        let passo = match v.byte_stride {
            Some(passo) if passo < tamanho_elemento => {
                return Err(invalido(format!(
                    "o byteStride {passo} é menor que o tamanho do elemento ({tamanho_elemento} bytes)"
                )));
            }
            Some(passo) => passo,
            None => tamanho_elemento,
        };
        // Bytes que o acessor ocupa, contados a partir do seu byteOffset.
        let ocupado = match acessor.count {
            0 => Some(0),
            n => (n - 1)
                .checked_mul(passo)
                .and_then(|v| v.checked_add(tamanho_elemento)),
        }
        .ok_or_else(|| invalido("contagem de elementos grande demais".to_string()))?;
        // Confere contra o bufferView e o buffer, antes de qualquer alocação.
        let regiao = dados.regiao(
            indice,
            visao,
            acessor.byte_offset,
            Some(ocupado),
            "os dados",
        )?;
        Ok(Base {
            dados: regiao,
            passo,
        })
    }

    fn abrir_esparso(
        dados: &Dados<'a>,
        indice: usize,
        e: &EsparsoJson,
        contagem: usize,
        tamanho_elemento: usize,
    ) -> Result<Esparso<'a>, ErroGltf> {
        let invalido = |motivo: String| ErroGltf::AcessorInvalido {
            acessor: indice,
            motivo,
        };
        if e.count > contagem {
            return Err(invalido(format!(
                "o acessor esparso tem {} substituições, mais que os {contagem} elementos",
                e.count
            )));
        }
        let tipo_indice = match Componente::de_codigo(e.indices.component_type) {
            Some(t @ (Componente::U8 | Componente::U16 | Componente::U32)) => t,
            _ => {
                return Err(invalido(
                    "os índices do acessor esparso devem ser u8, u16 ou u32".to_string(),
                ));
            }
        };
        let bytes_indices = e
            .count
            .checked_mul(tipo_indice.tamanho())
            .ok_or_else(|| invalido("contagem esparsa grande demais".to_string()))?;
        let bytes_valores = e
            .count
            .checked_mul(tamanho_elemento)
            .ok_or_else(|| invalido("contagem esparsa grande demais".to_string()))?;
        let indices = dados.regiao(
            indice,
            e.indices.buffer_view,
            e.indices.byte_offset,
            Some(bytes_indices),
            "os índices do acessor esparso",
        )?;
        let valores = dados.regiao(
            indice,
            e.values.buffer_view,
            e.values.byte_offset,
            Some(bytes_valores),
            "os valores do acessor esparso",
        )?;
        // Só chega aqui com bytes que sustentam a contagem; falta limitar o trabalho.
        let gasto = dados.usado_esparso.get().saturating_add(e.count);
        if gasto > dados.limite_esparso {
            return Err(ErroGltf::LimiteExcedido {
                limite: "o total de elementos verificados em acessores esparsos",
                valor: gasto as u64,
                maximo: dados.limite_esparso as u64,
            });
        }
        dados.usado_esparso.set(gasto);
        let esparso = Esparso {
            contagem: e.count,
            indices,
            tipo_indice,
            valores,
        };
        // Índices estritamente crescentes e dentro do acessor (exigência do glTF; a
        // busca binária em `ler` depende disso).
        let mut anterior: Option<usize> = None;
        for j in 0..esparso.contagem {
            let atual = esparso
                .indice(j)
                .ok_or_else(|| invalido("índice esparso ilegível".to_string()))?;
            if atual >= contagem {
                return Err(invalido(format!(
                    "o índice esparso {atual} está fora do acessor ({contagem} elementos)"
                )));
            }
            if anterior.is_some_and(|a| a >= atual) {
                return Err(invalido(
                    "os índices do acessor esparso não são estritamente crescentes".to_string(),
                ));
            }
            anterior = Some(atual);
        }
        Ok(esparso)
    }

    /// Lê o elemento `i` (até 4 componentes; os que sobram valem 0).
    pub(super) fn ler(&self, i: usize) -> Result<[f64; 4], ErroGltf> {
        let fora = || ErroGltf::AcessorInvalido {
            acessor: self.indice,
            motivo: format!("elemento {i} fora do acessor ({} elementos)", self.contagem),
        };
        if i >= self.contagem {
            return Err(fora());
        }
        if let Some(esparso) = &self.esparso
            && let Some(j) = esparso.procurar(i)
        {
            let inicio = j.checked_mul(self.tamanho_elemento).ok_or_else(fora)?;
            let bytes = esparso.valores.get(inicio..).ok_or_else(fora)?;
            return self.elemento(bytes).ok_or_else(fora);
        }
        let Some(base) = &self.base else {
            return Ok([0.0; 4]);
        };
        let inicio = i.checked_mul(base.passo).ok_or_else(fora)?;
        let bytes = base.dados.get(inicio..).ok_or_else(fora)?;
        self.elemento(bytes).ok_or_else(fora)
    }

    /// Converte os primeiros `componentes` valores de `bytes`.
    fn elemento(&self, bytes: &[u8]) -> Option<[f64; 4]> {
        let tamanho = self.tipo.tamanho();
        let mut saida = [0.0; 4];
        for (c, destino) in saida.iter_mut().enumerate().take(self.componentes) {
            let inicio = c * tamanho;
            let parte = bytes.get(inicio..inicio.checked_add(tamanho)?)?;
            *destino = self.tipo.converter(parte, self.normalizado)?;
        }
        Some(saida)
    }
}

impl Esparso<'_> {
    /// Índice (no acessor) da `j`-ésima substituição.
    fn indice(&self, j: usize) -> Option<usize> {
        let tamanho = self.tipo_indice.tamanho();
        let inicio = j.checked_mul(tamanho)?;
        let bytes = self.indices.get(inicio..inicio.checked_add(tamanho)?)?;
        let valor = self.tipo_indice.converter(bytes, false)?;
        // O valor veio de um inteiro de até 32 bits: a conversão é exata.
        Some(valor as usize)
    }

    /// Posição `j` da substituição do elemento `i`, se houver (busca binária).
    fn procurar(&self, i: usize) -> Option<usize> {
        let (mut baixo, mut alto) = (0usize, self.contagem);
        while baixo < alto {
            let meio = baixo + (alto - baixo) / 2;
            match self.indice(meio)?.cmp(&i) {
                std::cmp::Ordering::Equal => return Some(meio),
                std::cmp::Ordering::Less => baixo = meio + 1,
                std::cmp::Ordering::Greater => alto = meio,
            }
        }
        None
    }
}
