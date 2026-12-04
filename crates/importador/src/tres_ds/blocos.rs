//! Blocos do 3DS: identificador (u16) e tamanho (u32, com o cabeçalho de 6 bytes), em
//! little-endian, e um leitor de campos com conferência de limites.

use super::erro::Erro3ds;
use std::cell::Cell;

/// Tamanho do cabeçalho de um bloco (id u16 + tamanho u32).
pub(super) const TAMANHO_CABECALHO: usize = 6;

// Identificadores dos blocos lidos.
pub(super) const PRINCIPAL: u16 = 0x4D4D;
pub(super) const EDITOR: u16 = 0x3D3D;
pub(super) const ESCALA_MESTRE: u16 = 0x0100;
pub(super) const MATERIAL: u16 = 0xAFFF;
pub(super) const OBJETO: u16 = 0x4000;
pub(super) const MALHA: u16 = 0x4100;
pub(super) const VERTICES: u16 = 0x4110;
pub(super) const FACES: u16 = 0x4120;
pub(super) const MATERIAL_DAS_FACES: u16 = 0x4130;
pub(super) const UVS: u16 = 0x4140;
pub(super) const MATRIZ: u16 = 0x4160;
pub(super) const KEYFRAMER: u16 = 0xB000;
pub(super) const NO_DE_OBJETO: u16 = 0xB002;
pub(super) const CABECALHO_DO_NO: u16 = 0xB010;
pub(super) const NOME_DA_INSTANCIA: u16 = 0xB011;
pub(super) const ID_DO_NO: u16 = 0xB030;

/// Um bloco: o identificador e o conteúdo (sem o cabeçalho).
#[derive(Clone, Copy)]
pub(super) struct Bloco<'a> {
    pub id: u16,
    pub dados: &'a [u8],
    /// Posição do cabeçalho do bloco, desde o começo do arquivo.
    pub posicao: usize,
    /// Contador (compartilhado por todos os blocos do arquivo) dos blocos pai que
    /// terminam com bytes soltos.
    soltos: &'a Cell<usize>,
}

impl<'a> Bloco<'a> {
    /// Leitor de campos sobre o conteúdo inteiro do bloco.
    pub fn leitor(&self) -> Leitor<'a> {
        Leitor {
            dados: self.dados,
            cursor: 0,
            id: self.id,
            posicao: self.posicao,
        }
    }

    /// Erro de estrutura neste bloco.
    pub fn invalido(&self, motivo: &'static str) -> Erro3ds {
        Erro3ds::BlocoInvalido {
            id: self.id,
            posicao: self.posicao,
            motivo,
        }
    }

    /// Percorre os blocos filhos que formam todo o conteúdo.
    pub fn filhos(&self) -> Blocos<'a> {
        self.filhos_em(self.dados, self.posicao + TAMANHO_CABECALHO)
    }

    /// Percorre os blocos filhos em `dados` (o trecho do conteúdo depois dos campos
    /// próprios do bloco), que começa na posição `base` do arquivo.
    pub fn filhos_em(&self, dados: &'a [u8], base: usize) -> Blocos<'a> {
        Blocos::novo(dados, base, self.soltos)
    }
}

/// Sequência de blocos lado a lado dentro de um trecho de bytes. Cada item confere que
/// o tamanho declarado é de pelo menos 6 bytes e cabe no que resta do trecho; depois do
/// primeiro erro, a sequência termina. Menos de 6 bytes soltos no fim do trecho (o
/// preenchimento que alguns exportadores deixam) não são erro: são ignorados e contados.
pub(super) struct Blocos<'a> {
    dados: &'a [u8],
    cursor: usize,
    /// Posição do primeiro byte de `dados` desde o começo do arquivo.
    base: usize,
    soltos: &'a Cell<usize>,
    terminou: bool,
}

impl<'a> Blocos<'a> {
    pub fn novo(
        dados: &'a [u8],
        base: usize,
        soltos: &'a Cell<usize>,
    ) -> Self {
        Self {
            dados,
            cursor: 0,
            base,
            soltos,
            terminou: false,
        }
    }

    /// Bytes que ainda não foram percorridos.
    pub fn resto(&self) -> &'a [u8] {
        self.dados.get(self.cursor..).unwrap_or_default()
    }

    fn falha(
        &mut self,
        id: u16,
        posicao: usize,
        motivo: &'static str,
    ) -> Option<Result<Bloco<'a>, Erro3ds>> {
        self.terminou = true;
        Some(Err(Erro3ds::BlocoInvalido {
            id,
            posicao,
            motivo,
        }))
    }
}

impl<'a> Iterator for Blocos<'a> {
    type Item = Result<Bloco<'a>, Erro3ds>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.terminou || self.cursor >= self.dados.len() {
            return None;
        }
        let posicao = self.base.saturating_add(self.cursor);
        let restante = self.resto();
        let Some(cabecalho) = restante.get(..TAMANHO_CABECALHO) else {
            // Preenchimento no fim do bloco pai: ignorado, só contado.
            self.soltos.set(self.soltos.get() + 1);
            self.terminou = true;
            return None;
        };
        let id = u16::from_le_bytes([cabecalho[0], cabecalho[1]]);
        let tamanho = u32::from_le_bytes([cabecalho[2], cabecalho[3], cabecalho[4], cabecalho[5]]);
        let Ok(tamanho) = usize::try_from(tamanho) else {
            return self.falha(id, posicao, "é grande demais para esta plataforma");
        };
        if tamanho < TAMANHO_CABECALHO {
            return self.falha(
                id,
                posicao,
                "declara um tamanho menor que o do próprio cabeçalho (6 bytes)",
            );
        }
        let Some(dados) = restante.get(TAMANHO_CABECALHO..tamanho) else {
            return self.falha(
                id,
                posicao,
                "declara um tamanho maior que o do bloco que o contém (arquivo incompleto ou corrompido)",
            );
        };
        self.cursor += tamanho;
        Some(Ok(Bloco {
            id,
            dados,
            posicao,
            soltos: self.soltos,
        }))
    }
}

/// Leitor de campos do conteúdo de um bloco, sempre com limites conferidos.
pub(super) struct Leitor<'a> {
    dados: &'a [u8],
    cursor: usize,
    id: u16,
    posicao: usize,
}

impl<'a> Leitor<'a> {
    fn curto(&self) -> Erro3ds {
        Erro3ds::BlocoInvalido {
            id: self.id,
            posicao: self.posicao,
            motivo: "tem conteúdo menor que o esperado",
        }
    }

    /// Os próximos `n` bytes.
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], Erro3ds> {
        let fim = self.cursor.checked_add(n).ok_or_else(|| self.curto())?;
        let trecho = self
            .dados
            .get(self.cursor..fim)
            .ok_or_else(|| self.curto())?;
        self.cursor = fim;
        Ok(trecho)
    }

    pub fn u8(&mut self) -> Result<u8, Erro3ds> {
        Ok(self.bytes(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16, Erro3ds> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16(&mut self) -> Result<i16, Erro3ds> {
        let b = self.bytes(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    pub fn f32(&mut self) -> Result<f32, Erro3ds> {
        let b = self.bytes(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Texto terminado em zero. O texto vem em UTF-8 se for válido; senão, cada byte vale
    /// o caractere Latin-1 de mesmo código (o que os programas antigos gravavam).
    pub fn nome(&mut self) -> Result<String, Erro3ds> {
        let resto = self.dados.get(self.cursor..).unwrap_or_default();
        let Some(tamanho) = resto.iter().position(|&b| b == 0) else {
            return Err(Erro3ds::BlocoInvalido {
                id: self.id,
                posicao: self.posicao,
                motivo: "tem um nome que não termina com o byte zero",
            });
        };
        let texto = &resto[..tamanho];
        self.cursor += tamanho + 1;
        Ok(match std::str::from_utf8(texto) {
            Ok(t) => t.to_string(),
            Err(_) => texto.iter().map(|&b| char::from(b)).collect(),
        })
    }

    /// O que ainda não foi lido, e a posição desse trecho desde o começo do arquivo.
    pub fn resto(&self) -> (&'a [u8], usize) {
        (
            self.dados.get(self.cursor..).unwrap_or_default(),
            self.posicao + TAMANHO_CABECALHO + self.cursor,
        )
    }

    /// Erro de estrutura no bloco deste leitor.
    pub fn invalido(&self, motivo: &'static str) -> Erro3ds {
        Erro3ds::BlocoInvalido {
            id: self.id,
            posicao: self.posicao,
            motivo,
        }
    }
}
