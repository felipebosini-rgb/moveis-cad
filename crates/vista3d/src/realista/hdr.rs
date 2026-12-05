//! Leitor de imagens HDR no formato **Radiance RGBE** (`.hdr`), feito à mão.
//!
//! O arquivo é um dado **não confiável**: o leitor confere o cabeçalho, limita as dimensões e o
//! tamanho decodificado, nunca indexa fora do buffer e devolve [`ErroHdr`] em vez de entrar em
//! pânico (há um teste que alimenta o leitor com lixo e com arquivos truncados).
//!
//! Suporta o que os arquivos reais usam: `FORMAT=32-bit_rle_rgbe`, resolução `-Y h +X w` (de cima
//! para baixo) ou `+Y h +X w` (de baixo para cima), pixels sem compressão, com a compressão
//! por canal ("novo RLE", a mais comum) e com a antiga (`1 1 1 n`). Os demais eixos e o formato
//! XYZE são recusados.

use std::fmt;

/// Maior largura ou altura aceita.
pub const DIMENSAO_MAXIMA: usize = 8192;
/// Maior número de pixels aceito: 4096 x 2048, o HDR equirretangular de 4K. Na memória são 12
/// bytes por pixel, ou seja, 96 MiB no pior caso; o programa só usa até 2048 de largura no fundo
/// e até 256 por face no IBL, então imagens maiores só gastariam memória (uma máquina fraca, com
/// GPU integrada, divide a RAM com a placa). Um HDR de 8K precisa ser reduzido antes de abrir.
pub const PIXELS_MAXIMOS: usize = 4096 * 2048;
/// Maior cabeçalho aceito, em bytes.
const CABECALHO_MAXIMO: usize = 4096;

/// O HDR embutido no programa: "Quarry 01" da Poly Haven (CC0). Ver `ativos/`.
pub const HDR_EMBUTIDO: &[u8] = include_bytes!("../../ativos/quarry_01_1k.hdr");

/// Imagem de ponto flutuante em RGB linear.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagemHdr {
    pub largura: usize,
    pub altura: usize,
    /// Linha por linha, de cima para baixo.
    pub pixels: Vec<[f32; 3]>,
}

impl ImagemHdr {
    /// O pixel `(x, y)`; fora da imagem, o do canto mais próximo.
    pub fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let x = x.min(self.largura.saturating_sub(1));
        let y = y.min(self.altura.saturating_sub(1));
        self.pixels
            .get(y * self.largura + x)
            .copied()
            .unwrap_or([0.0; 3])
    }

    /// Amostra bilinear com repetição na horizontal (a imagem é equirretangular) e pinça na
    /// vertical. `u` e `v` em 0..1, `v = 0` no topo.
    pub fn amostrar(&self, u: f32, v: f32) -> [f32; 3] {
        if self.pixels.is_empty() {
            return [0.0; 3];
        }
        let fx = u * self.largura as f32 - 0.5;
        let fy = (v * self.altura as f32 - 0.5).clamp(0.0, (self.altura - 1) as f32);
        let x0 = fx.floor();
        let (tx, ty) = (fx - x0, fy - fy.floor());
        let ix = |x: f32| (x as i64).rem_euclid(self.largura as i64) as usize;
        let (xa, xb) = (ix(x0), ix(x0 + 1.0));
        let (ya, yb) = (
            fy.floor() as usize,
            (fy.floor() as usize + 1).min(self.altura - 1),
        );
        let mut r = [0.0; 3];
        for (c, saida) in r.iter_mut().enumerate() {
            let topo = self.pixel(xa, ya)[c] * (1.0 - tx) + self.pixel(xb, ya)[c] * tx;
            let base = self.pixel(xa, yb)[c] * (1.0 - tx) + self.pixel(xb, yb)[c] * tx;
            *saida = topo * (1.0 - ty) + base * ty;
        }
        r
    }
}

/// Fator inteiro de redução (por blocos) para que o **maior lado** de uma imagem
/// `largura × altura` caiba em `maximo`: 1 se já cabe. É o que mantém uma imagem alta e estreita
/// (16 × 4096) dentro do limite de textura do dispositivo, tanto quanto uma larga.
pub fn fator_de_reducao(largura: usize, altura: usize, maximo: usize) -> usize {
    let m = maximo.max(1);
    largura.div_ceil(m).max(altura.div_ceil(m)).max(1)
}

/// Dimensões da imagem `largura × altura` depois da redução por `fator` (nunca menos de 1).
pub fn dimensoes_reduzidas(largura: usize, altura: usize, fator: usize) -> (usize, usize) {
    ((largura / fator).max(1), (altura / fator).max(1))
}

impl ImagemHdr {
    /// Confere uma imagem montada à mão (os campos são públicos): lados não nulos, até
    /// [`DIMENSAO_MAXIMA`] e [`PIXELS_MAXIMOS`], e `pixels.len() == largura * altura`. Só a que
    /// passa vira textura; as de [`ler_hdr`] sempre passam.
    pub fn validar(&self) -> Result<(), ErroHdr> {
        if self.largura == 0 || self.altura == 0 {
            return Err(ErroHdr::Vazia);
        }
        if self.largura > DIMENSAO_MAXIMA || self.altura > DIMENSAO_MAXIMA {
            return Err(ErroHdr::GrandeDemais);
        }
        match self.largura.checked_mul(self.altura) {
            Some(n) if n > PIXELS_MAXIMOS => Err(ErroHdr::GrandeDemais),
            Some(n) if n == self.pixels.len() => Ok(()),
            _ => Err(ErroHdr::DadosInvalidos),
        }
    }

    /// A imagem reduzida (por média de blocos inteiros) até que o **maior lado** caiba em
    /// `lado_maximo`, para virar textura. Devolve a própria imagem se já cabe.
    pub fn reduzida_para(&self, lado_maximo: usize) -> std::borrow::Cow<'_, ImagemHdr> {
        let fator = fator_de_reducao(self.largura, self.altura, lado_maximo);
        if fator <= 1 || self.pixels.is_empty() {
            return std::borrow::Cow::Borrowed(self);
        }
        let (l, a) = dimensoes_reduzidas(self.largura, self.altura, fator);
        let mut pixels = Vec::with_capacity(l * a);
        for y in 0..a {
            for x in 0..l {
                let mut soma = [0.0f32; 3];
                for dy in 0..fator {
                    for dx in 0..fator {
                        let p = self.pixel(x * fator + dx, y * fator + dy);
                        for c in 0..3 {
                            soma[c] += p[c];
                        }
                    }
                }
                let k = 1.0 / (fator * fator) as f32;
                pixels.push([soma[0] * k, soma[1] * k, soma[2] * k]);
            }
        }
        std::borrow::Cow::Owned(ImagemHdr {
            largura: l,
            altura: a,
            pixels,
        })
    }
}

/// Por que um arquivo `.hdr` foi recusado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroHdr {
    /// Não começa com `#?`.
    AssinaturaInvalida,
    /// Cabeçalho sem fim, grande demais ou sem linha de resolução.
    CabecalhoInvalido,
    /// `FORMAT` diferente de `32-bit_rle_rgbe` (por exemplo XYZE).
    FormatoNaoSuportado,
    /// Resolução que não é `-Y h +X w` nem `+Y h +X w`.
    OrientacaoNaoSuportada,
    /// Largura ou altura zero.
    Vazia,
    /// Maior que [`DIMENSAO_MAXIMA`] ou [`PIXELS_MAXIMOS`].
    GrandeDemais,
    /// Os dados acabam antes do fim da imagem, ou uma corrida passa do fim da linha.
    DadosInvalidos,
}

impl fmt::Display for ErroHdr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErroHdr::AssinaturaInvalida => "o arquivo não é uma imagem Radiance (.hdr)",
            ErroHdr::CabecalhoInvalido => "cabeçalho .hdr inválido",
            ErroHdr::FormatoNaoSuportado => "formato .hdr não suportado (só RGBE)",
            ErroHdr::OrientacaoNaoSuportada => "orientação .hdr não suportada",
            ErroHdr::Vazia => "imagem .hdr vazia",
            ErroHdr::GrandeDemais => "imagem .hdr grande demais",
            ErroHdr::DadosInvalidos => "dados .hdr truncados ou inválidos",
        })
    }
}

impl std::error::Error for ErroHdr {}

/// Lê um arquivo Radiance RGBE da memória.
pub fn ler_hdr(bytes: &[u8]) -> Result<ImagemHdr, ErroHdr> {
    if !bytes.starts_with(b"#?") {
        return Err(ErroHdr::AssinaturaInvalida);
    }
    // Linhas do cabeçalho até a linha em branco; depois vem a linha de resolução.
    let mut pos = 0usize;
    let linha_de = |pos: &mut usize| -> Result<&[u8], ErroHdr> {
        let ini = *pos;
        let limite = bytes.len().min(CABECALHO_MAXIMO);
        let fim = bytes[ini.min(limite)..limite]
            .iter()
            .position(|b| *b == b'\n')
            .ok_or(ErroHdr::CabecalhoInvalido)?
            + ini;
        *pos = fim + 1;
        Ok(&bytes[ini..fim])
    };
    loop {
        let linha = linha_de(&mut pos)?;
        if linha.iter().all(|b| b.is_ascii_whitespace()) {
            break;
        }
        if let Some(formato) = linha.strip_prefix(b"FORMAT=")
            && formato.trim_ascii() != b"32-bit_rle_rgbe"
        {
            return Err(ErroHdr::FormatoNaoSuportado);
        }
    }
    let resolucao = linha_de(&mut pos)?;
    let texto = std::str::from_utf8(resolucao).map_err(|_| ErroHdr::CabecalhoInvalido)?;
    let partes: Vec<&str> = texto.split_ascii_whitespace().collect();
    let [eixo_y, altura, eixo_x, largura] = partes[..] else {
        return Err(ErroHdr::CabecalhoInvalido);
    };
    let de_baixo_para_cima = match (eixo_y, eixo_x) {
        ("-Y", "+X") => false,
        ("+Y", "+X") => true,
        _ => return Err(ErroHdr::OrientacaoNaoSuportada),
    };
    let altura: usize = altura.parse().map_err(|_| ErroHdr::CabecalhoInvalido)?;
    let largura: usize = largura.parse().map_err(|_| ErroHdr::CabecalhoInvalido)?;
    if largura == 0 || altura == 0 {
        return Err(ErroHdr::Vazia);
    }
    if largura > DIMENSAO_MAXIMA
        || altura > DIMENSAO_MAXIMA
        || largura.saturating_mul(altura) > PIXELS_MAXIMOS
    {
        return Err(ErroHdr::GrandeDemais);
    }

    let mut dados = &bytes[pos..];
    // Toda linha ocupa ao menos 4 bytes: um arquivo curto demais falha antes de alocar a imagem.
    if dados.len() / 4 < altura {
        return Err(ErroHdr::DadosInvalidos);
    }
    // Um único `Vec` com o tamanho final (zerado, as páginas só existem quando escritas): cada
    // linha é decodificada e convertida direto no lugar dela, sem guardar as linhas e achatar
    // depois (o que dobrava o pico de memória).
    let mut pixels = vec![[0.0f32; 3]; largura * altura];
    let mut buffer = vec![[0u8; 4]; largura];
    for i in 0..altura {
        ler_linha(&mut dados, &mut buffer)?;
        let y = if de_baixo_para_cima {
            altura - 1 - i
        } else {
            i
        };
        for (destino, p) in pixels[y * largura..(y + 1) * largura]
            .iter_mut()
            .zip(&buffer)
        {
            *destino = rgbe_para_float(*p);
        }
    }
    Ok(ImagemHdr {
        largura,
        altura,
        pixels,
    })
}

/// Converte um pixel RGBE em RGB linear: `m · 2^(e − 136)` (o expoente tem viés 128 e a
/// mantissa de 8 bits vale 0..255).
fn rgbe_para_float(p: [u8; 4]) -> [f32; 3] {
    if p[3] == 0 {
        return [0.0; 3];
    }
    // Potência de dois exata (o expoente vai de -135 a 119). A conta é em f64: 2^-135 já é
    // subnormal em f32, e `powi` em f32 não é exata nessa faixa (dependendo do que o compilador
    // dobra como constante, dá 0). Em f64 ela é normal, e a mantissa de 8 bits cabe sem erro.
    let f = 2.0f64.powi(i32::from(p[3]) - 136);
    [
        (f64::from(p[0]) * f) as f32,
        (f64::from(p[1]) * f) as f32,
        (f64::from(p[2]) * f) as f32,
    ]
}

fn pegar<'a>(dados: &mut &'a [u8], n: usize) -> Result<&'a [u8], ErroHdr> {
    if dados.len() < n {
        return Err(ErroHdr::DadosInvalidos);
    }
    let (a, b) = dados.split_at(n);
    *dados = b;
    Ok(a)
}

/// Lê uma linha de pixels RGBE (com qualquer uma das três codificações) para `saida`.
fn ler_linha(dados: &mut &[u8], saida: &mut [[u8; 4]]) -> Result<(), ErroHdr> {
    let largura = saida.len();
    // Novo RLE: 2 2 hi lo, com a largura em hi:lo (8 a 32767).
    if (8..=0x7fff).contains(&largura) && dados.len() >= 4 && dados[0] == 2 && dados[1] == 2 {
        let declarada = (usize::from(dados[2]) << 8) | usize::from(dados[3]);
        if dados[2] & 0x80 == 0 {
            if declarada != largura {
                return Err(ErroHdr::DadosInvalidos);
            }
            pegar(dados, 4)?;
            for canal in 0..4 {
                let mut x = 0;
                while x < largura {
                    let n = usize::from(pegar(dados, 1)?[0]);
                    if n > 128 {
                        // Corrida: `n - 128` cópias do próximo byte.
                        let cont = n - 128;
                        let valor = pegar(dados, 1)?[0];
                        if x + cont > largura {
                            return Err(ErroHdr::DadosInvalidos);
                        }
                        for p in &mut saida[x..x + cont] {
                            p[canal] = valor;
                        }
                        x += cont;
                    } else {
                        // Bytes literais.
                        if n == 0 || x + n > largura {
                            return Err(ErroHdr::DadosInvalidos);
                        }
                        let lit = pegar(dados, n)?;
                        for (p, v) in saida[x..x + n].iter_mut().zip(lit) {
                            p[canal] = *v;
                        }
                        x += n;
                    }
                }
            }
            return Ok(());
        }
    }
    // Sem compressão, com o RLE antigo (1 1 1 n repete o pixel anterior n << deslocamento vezes).
    let mut x = 0;
    let mut deslocamento = 0u32;
    while x < largura {
        let p = pegar(dados, 4)?;
        let pixel = [p[0], p[1], p[2], p[3]];
        if pixel[..3] == [1, 1, 1] {
            if x == 0 {
                return Err(ErroHdr::DadosInvalidos);
            }
            let cont = usize::from(pixel[3])
                .checked_shl(deslocamento)
                .filter(|c| *c <= largura)
                .ok_or(ErroHdr::DadosInvalidos)?;
            if x + cont > largura {
                return Err(ErroHdr::DadosInvalidos);
            }
            let anterior = saida[x - 1];
            for q in &mut saida[x..x + cont] {
                *q = anterior;
            }
            x += cont;
            deslocamento += 8;
            if deslocamento > 16 {
                return Err(ErroHdr::DadosInvalidos);
            }
        } else {
            saida[x] = pixel;
            x += 1;
            deslocamento = 0;
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cabecalho(orientacao: &str) -> Vec<u8> {
        format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n{orientacao}\n").into_bytes()
    }

    #[test]
    fn rgbe_converte_como_o_radiance() {
        // (128, 64, 0, e = 129): 128 · 2^(129−136) = 1,0 e 0,5.
        let p = rgbe_para_float([128, 64, 0, 129]);
        assert!((p[0] - 1.0).abs() < 1e-6 && (p[1] - 0.5).abs() < 1e-6 && p[2] == 0.0);
        assert_eq!(rgbe_para_float([200, 200, 200, 0]), [0.0; 3]);
        // Expoentes grandes e pequenos não estouram.
        assert!(
            rgbe_para_float([255, 255, 255, 255])
                .iter()
                .all(|v| v.is_finite())
        );
        assert!(
            rgbe_para_float([255, 255, 255, 1])
                .iter()
                .all(|v| *v >= 0.0)
        );
        // Termina em 1,0 com e = 136 e mantissa 1.
        assert_eq!(rgbe_para_float([1, 1, 1, 136]), [1.0; 3]);
    }

    #[test]
    fn le_pixels_sem_compressao() {
        let mut f = cabecalho("-Y 1 +X 2");
        f.extend_from_slice(&[128, 128, 128, 129, 0, 0, 64, 129]);
        let i = ler_hdr(&f).expect("ler");
        assert_eq!((i.largura, i.altura), (2, 1));
        assert_eq!(i.pixels[0], [1.0, 1.0, 1.0]);
        assert_eq!(i.pixels[1], [0.0, 0.0, 0.5]);
    }

    #[test]
    fn le_o_novo_rle_com_corrida_e_literais() {
        // Largura 10: cada canal = corrida de 6 + 4 literais.
        let mut f = cabecalho("-Y 1 +X 10");
        f.extend_from_slice(&[2, 2, 0, 10]);
        for canal in 0..4u8 {
            f.extend_from_slice(&[128 + 6, 100 + canal, 4]);
            f.extend_from_slice(&[1 + canal, 2 + canal, 3 + canal, 4 + canal]);
        }
        let i = ler_hdr(&f).expect("ler");
        assert_eq!(i.pixels.len(), 10);
        let esperado = |m: [u8; 4]| rgbe_para_float(m);
        assert_eq!(i.pixels[0], esperado([100, 101, 102, 103]));
        assert_eq!(i.pixels[5], esperado([100, 101, 102, 103]));
        assert_eq!(i.pixels[6], esperado([1, 2, 3, 4]));
        assert_eq!(i.pixels[9], esperado([4, 5, 6, 7]));
    }

    #[test]
    fn mais_y_inverte_as_linhas() {
        let mut f = cabecalho("+Y 2 +X 1");
        f.extend_from_slice(&[128, 128, 128, 129, 64, 64, 64, 129]);
        let i = ler_hdr(&f).expect("ler");
        assert_eq!(i.pixels[0], [0.5; 3]);
        assert_eq!(i.pixels[1], [1.0; 3]);
    }

    #[test]
    fn recusa_arquivos_ruins_sem_panico() {
        assert_eq!(ler_hdr(b""), Err(ErroHdr::AssinaturaInvalida));
        assert_eq!(ler_hdr(b"PNG..."), Err(ErroHdr::AssinaturaInvalida));
        assert_eq!(
            ler_hdr(b"#?RADIANCE\nFORMAT=32-bit"),
            Err(ErroHdr::CabecalhoInvalido)
        );
        let mut f = b"#?RADIANCE\nFORMAT=32-bit_rle_xyze\n\n-Y 1 +X 1\n".to_vec();
        f.extend_from_slice(&[0; 4]);
        assert_eq!(ler_hdr(&f), Err(ErroHdr::FormatoNaoSuportado));
        assert_eq!(
            ler_hdr(&cabecalho("+X 1 +Y 1")),
            Err(ErroHdr::OrientacaoNaoSuportada)
        );
        assert_eq!(ler_hdr(&cabecalho("-Y 0 +X 5")), Err(ErroHdr::Vazia));
        assert_eq!(
            ler_hdr(&cabecalho("-Y 99999999 +X 99999999")),
            Err(ErroHdr::GrandeDemais)
        );
        assert_eq!(
            ler_hdr(&cabecalho("-Y 5000 +X 5000")),
            Err(ErroHdr::GrandeDemais)
        );
        // Acima de 4096 x 2048 pixels, e com um lado acima de DIMENSAO_MAXIMA, é recusado.
        assert_eq!(
            ler_hdr(&cabecalho("-Y 4096 +X 4096")),
            Err(ErroHdr::GrandeDemais)
        );
        assert_eq!(
            ler_hdr(&cabecalho("-Y 1 +X 9000")),
            Err(ErroHdr::GrandeDemais)
        );
        assert_eq!(
            ler_hdr(&cabecalho("-Y abc +X 5")),
            Err(ErroHdr::CabecalhoInvalido)
        );
        // Dimensão no limite e nenhum dado: falha cedo, sem alocar a imagem.
        assert_eq!(
            ler_hdr(&cabecalho("-Y 2048 +X 4096")),
            Err(ErroHdr::DadosInvalidos)
        );
        // Corrida que passa do fim da linha.
        let mut f = cabecalho("-Y 1 +X 8");
        f.extend_from_slice(&[2, 2, 0, 8, 128 + 100, 7]);
        assert_eq!(ler_hdr(&f), Err(ErroHdr::DadosInvalidos));
        // Largura declarada diferente da do cabeçalho.
        let mut f = cabecalho("-Y 1 +X 8");
        f.extend_from_slice(&[2, 2, 0, 9]);
        assert_eq!(ler_hdr(&f), Err(ErroHdr::DadosInvalidos));
        // Corrida do RLE antigo sem pixel anterior.
        let mut f = cabecalho("-Y 1 +X 4");
        f.extend_from_slice(&[1, 1, 1, 2]);
        assert_eq!(ler_hdr(&f), Err(ErroHdr::DadosInvalidos));
    }

    #[test]
    fn lixo_e_truncamentos_nunca_causam_panico() {
        // Todos os prefixos do arquivo embutido e variações com bytes trocados.
        let embutido = HDR_EMBUTIDO;
        for corte in (0..embutido.len().min(3000)).step_by(7) {
            let _ = ler_hdr(&embutido[..corte]);
        }
        // Sequência pseudoaleatória fixa (nada de relógio).
        let mut estado = 0x1234_5678u32;
        let mut proximo = || {
            estado = estado.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (estado >> 24) as u8
        };
        for _ in 0..300 {
            let mut f = cabecalho("-Y 3 +X 20");
            let n = usize::from(proximo()) % 200;
            f.extend((0..n).map(|_| proximo()));
            let _ = ler_hdr(&f);
        }
    }

    #[test]
    fn o_ceu_embutido_carrega_com_1024_por_512_e_tem_sol() {
        let i = ler_hdr(HDR_EMBUTIDO).expect("o HDR embutido precisa ser válido");
        assert_eq!((i.largura, i.altura), (1024, 512));
        assert!(
            i.pixels
                .iter()
                .all(|p| p.iter().all(|c| c.is_finite() && *c >= 0.0))
        );
        let maximo = i.pixels.iter().flat_map(|p| *p).fold(0.0f32, f32::max);
        assert!(maximo > 1.0, "um céu HDR tem valores acima de 1: {maximo}");
        let media: f32 = i.pixels.iter().map(|p| p[1]).sum::<f32>() / i.pixels.len() as f32;
        assert!(media > 0.01 && media < 100.0, "{media}");
    }

    #[test]
    fn reducao_faz_a_media_dos_blocos() {
        let i = ImagemHdr {
            largura: 4,
            altura: 2,
            pixels: vec![
                [0.0; 3], [2.0; 3], [4.0; 3], [4.0; 3], [2.0; 3], [2.0; 3], [0.0; 3], [8.0; 3],
            ],
        };
        let r = i.reduzida_para(2);
        assert_eq!((r.largura, r.altura), (2, 1));
        assert_eq!(r.pixels, vec![[1.5; 3], [4.0; 3]]);
        assert_eq!(i.reduzida_para(4).largura, 4);
    }

    #[test]
    fn a_reducao_olha_o_maior_lado_e_nao_so_a_largura() {
        // O achado da revisão: 16 x 4096 passava intacto e virava textura de altura 4096.
        assert_eq!(fator_de_reducao(16, 4096, 2048), 2);
        assert_eq!(fator_de_reducao(4096, 16, 2048), 2);
        assert_eq!(fator_de_reducao(4096, 2048, 2048), 2);
        assert_eq!(fator_de_reducao(8192, 8192, 2048), 4);
        assert_eq!(fator_de_reducao(1024, 512, 2048), 1);
        assert_eq!(fator_de_reducao(2049, 3, 2048), 2);
        assert_eq!(fator_de_reducao(0, 0, 0), 1);
        // Depois da redução o maior lado cabe sempre.
        for (l, a) in [(16, 4096), (4096, 16), (5000, 7), (7, 8191), (8192, 1)] {
            let f = fator_de_reducao(l, a, 2048);
            let (rl, ra) = dimensoes_reduzidas(l, a, f);
            assert!(rl <= 2048 && ra <= 2048 && rl >= 1 && ra >= 1, "{l}x{a}");
        }
        let alta = ImagemHdr {
            largura: 4,
            altura: 16,
            pixels: vec![[1.0; 3]; 64],
        };
        let r = alta.reduzida_para(8);
        assert_eq!((r.largura, r.altura), (2, 8));
        assert_eq!(r.pixels.len(), 16);
    }

    #[test]
    fn imagem_montada_a_mao_e_validada() {
        let boa = ImagemHdr {
            largura: 4,
            altura: 2,
            pixels: vec![[0.0; 3]; 8],
        };
        assert_eq!(boa.validar(), Ok(()));
        assert_eq!(ler_hdr(HDR_EMBUTIDO).expect("ler").validar(), Ok(()));
        let com = |largura, altura, n| ImagemHdr {
            largura,
            altura,
            pixels: vec![[0.0; 3]; n],
        };
        assert_eq!(com(0, 5, 0).validar(), Err(ErroHdr::Vazia));
        assert_eq!(com(5, 0, 0).validar(), Err(ErroHdr::Vazia));
        // Quantidade de pixels diferente de largura x altura.
        assert_eq!(com(4, 2, 7).validar(), Err(ErroHdr::DadosInvalidos));
        assert_eq!(com(4, 2, 9).validar(), Err(ErroHdr::DadosInvalidos));
        assert_eq!(com(4, 2, 0).validar(), Err(ErroHdr::DadosInvalidos));
        // Grande demais (nem aloca os pixels: o teste só olha as dimensões).
        assert_eq!(com(9000, 1, 9000).validar(), Err(ErroHdr::GrandeDemais));
        assert_eq!(com(4097, 2048, 0).validar(), Err(ErroHdr::GrandeDemais));
        assert_eq!(
            com(usize::MAX, usize::MAX, 0).validar(),
            Err(ErroHdr::GrandeDemais)
        );
    }

    #[test]
    fn amostra_bilinear_repete_na_horizontal() {
        let i = ImagemHdr {
            largura: 2,
            altura: 1,
            pixels: vec![[0.0; 3], [1.0; 3]],
        };
        // Entre os centros dos dois pixels.
        assert!((i.amostrar(0.5, 0.5)[0] - 0.5).abs() < 1e-6);
        // Na borda esquerda mistura o último com o primeiro (repetição).
        assert!((i.amostrar(0.0, 0.5)[0] - 0.5).abs() < 1e-6);
        assert_eq!(i.amostrar(0.25, 0.5)[0], 0.0);
    }
}
