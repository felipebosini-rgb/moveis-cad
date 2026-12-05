//! Tamanhos de exportação e o plano de **blocos**: quando a imagem passa do limite de textura do
//! dispositivo, ela é desenhada em pedaços, cada um com uma **margem** para os efeitos de tela
//! (GTAO e seu desfoque, FXAA) olharem os mesmos vizinhos que olhariam na imagem inteira. Sem
//! GPU, só contas.
//!
//! # Regras do plano
//!
//! - O maior lado da imagem vai até [`LIMITE_MAIOR_LADO`] (3840, o "4K"). Acima disso é erro, e a
//!   mensagem diz o limite: a memória a 4K (alvos, passes e a imagem na RAM) fica em ~0,5 GB, e o
//!   dobro disso passaria do orçamento de 1 GB do projeto.
//! - Cada bloco tem um **conteúdo** (o retângulo da imagem que ele entrega) e um **alvo** (o
//!   retângulo que a GPU desenha: o conteúdo mais a margem, só nos lados que têm vizinho). Nas
//!   bordas da imagem não há margem: lá a imagem inteira também termina e os efeitos de tela
//!   prendem a leitura na borda, igual ao bloco.
//! - Conteúdos de largura e altura múltiplas de [`ALINHAMENTO_PX`] (32, o lado das regiões da grade
//!   de luzes) e margens múltiplas de 32: o alvo de cada bloco começa numa linha/coluna múltipla
//!   de 32, e as regiões das luzes de um bloco são as mesmas da imagem inteira.

use super::ErroExportacao;
use crate::realista::opcoes::QualidadeRealista;

/// Maior lado (largura ou altura) de uma imagem exportada, em pixels.
pub const LIMITE_MAIOR_LADO: u32 = 3840;
/// Menor lado aceito, em pixels.
pub const LADO_MINIMO: u32 = 16;
/// Os blocos e as margens são múltiplos disto (o lado, em pixels, das regiões da grade de luzes).
pub const ALINHAMENTO_PX: u32 = 32;

/// Os tamanhos predefinidos do diálogo de exportação: (rótulo, largura, altura).
pub const TAMANHOS_PREDEFINIDOS: [(&str, u32, u32); 4] = [
    ("1280 x 720 (HD)", 1280, 720),
    ("1920 x 1080 (Full HD)", 1920, 1080),
    ("2560 x 1440 (QHD)", 2560, 1440),
    ("3840 x 2160 (4K)", 3840, 2160),
];

/// Proporção da imagem exportada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProporcaoDaImagem {
    /// A da vista (largura / altura da janela de desenho).
    DaVista(f64),
    /// Uma escolhida: largura / altura.
    Fixa(f64),
}

impl ProporcaoDaImagem {
    pub fn valor(self) -> f64 {
        match self {
            ProporcaoDaImagem::DaVista(p) | ProporcaoDaImagem::Fixa(p) => p,
        }
    }
}

/// O tamanho (largura, altura) de uma imagem cujo **maior lado** vale `maior_lado`, na proporção
/// dada. Valida o resultado com [`validar_tamanho`].
pub fn tamanho_pelo_maior_lado(
    maior_lado: u32,
    proporcao: ProporcaoDaImagem,
) -> Result<(u32, u32), ErroExportacao> {
    let p = proporcao.valor();
    if !p.is_finite() || p <= 0.0 {
        return Err(ErroExportacao::TamanhoInvalido(format!(
            "proporção inválida ({p})"
        )));
    }
    let (l, a) = if p >= 1.0 {
        (f64::from(maior_lado), f64::from(maior_lado) / p)
    } else {
        (f64::from(maior_lado) * p, f64::from(maior_lado))
    };
    validar_tamanho(l.round() as u32, a.round().max(1.0) as u32)
}

/// Confere o tamanho: cada lado de [`LADO_MINIMO`] a [`LIMITE_MAIOR_LADO`].
pub fn validar_tamanho(largura: u32, altura: u32) -> Result<(u32, u32), ErroExportacao> {
    if largura.min(altura) < LADO_MINIMO {
        return Err(ErroExportacao::TamanhoInvalido(format!(
            "{largura} x {altura}: o menor lado precisa ter ao menos {LADO_MINIMO} pixels"
        )));
    }
    if largura.max(altura) > LIMITE_MAIOR_LADO {
        return Err(ErroExportacao::TamanhoInvalido(format!(
            "{largura} x {altura}: o maior lado passa do limite de {LIMITE_MAIOR_LADO} pixels"
        )));
    }
    Ok((largura, altura))
}

/// Um retângulo de pixels (origem no canto superior esquerdo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retangulo {
    pub x: u32,
    pub y: u32,
    pub largura: u32,
    pub altura: u32,
}

impl Retangulo {
    pub fn contem(&self, x: u32, y: u32) -> bool {
        x >= self.x && x < self.x + self.largura && y >= self.y && y < self.y + self.altura
    }
}

/// Um bloco da imagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bloco {
    /// O que o bloco entrega, em coordenadas da imagem inteira.
    pub conteudo: Retangulo,
    /// O que a GPU desenha (o conteúdo mais a margem), em coordenadas da imagem inteira.
    pub alvo: Retangulo,
}

/// Quantos pixels de margem os efeitos de tela pedem: o GTAO olha até `0,3 · altura` pixels (o
/// teto do raio na tela; no modo de compatibilidade, o menor entre esse e
/// [`QualidadeRealista::teto_raio_ao_px`], que não depende da altura: é o que deixa uma imagem
/// de 4K sair em blocos com textura de 2048) mais 1 (a normal vem dos vizinhos), os dois desfoques somam 4 + 4, e o FXAA
/// 9 (alcance de 8 pixels mais 1). Arredondado para cima a múltiplo de [`ALINHAMENTO_PX`].
/// Sem GTAO nem FXAA a margem é 0.
///
/// `altura_total` é a altura da **imagem inteira** (o teto do raio do GTAO acompanha ela, não a do
/// bloco). Este é o contrato que o teste de blocos confere: se o shader mudar o alcance, o teste
/// de "blocos iguais à imagem inteira" reprova.
pub fn margem_necessaria(
    qualidade: &QualidadeRealista,
    oclusao_ambiente: bool,
    altura_total: u32,
) -> u32 {
    let mut m = 0.0f64;
    if oclusao_ambiente {
        let mut alcance = (0.3 * f64::from(altura_total)).ceil();
        if qualidade.teto_raio_ao_px > 0 {
            alcance = alcance.min(f64::from(qualidade.teto_raio_ao_px));
        }
        m += alcance + 1.0 + 8.0;
    }
    if qualidade.fxaa {
        m += 9.0;
    }
    let m = m.ceil() as u32;
    m.div_ceil(ALINHAMENTO_PX) * ALINHAMENTO_PX
}

fn arredonda_para_cima(v: u32) -> u32 {
    v.div_ceil(ALINHAMENTO_PX) * ALINHAMENTO_PX
}

/// Divide um eixo de `total` pixels em faixas de conteúdo (início, tamanho) cujo alvo cabe em
/// `limite`. `Ok` com uma faixa só se `total <= limite`.
fn dividir_eixo(total: u32, limite: u32, margem: u32) -> Result<Vec<(u32, u32)>, ErroExportacao> {
    if total <= limite {
        return Ok(vec![(0, total)]);
    }
    // Pior caso: um bloco do meio tem margem dos dois lados.
    let util_maximo = limite.saturating_sub(2 * margem) / ALINHAMENTO_PX * ALINHAMENTO_PX;
    if util_maximo < ALINHAMENTO_PX {
        return Err(ErroExportacao::LimiteBaixoDemais { limite, margem });
    }
    let n = total.div_ceil(util_maximo);
    let util = arredonda_para_cima(total.div_ceil(n)).min(util_maximo);
    let mut faixas = Vec::with_capacity(n as usize);
    let mut inicio = 0;
    while inicio < total {
        let tam = util.min(total - inicio);
        faixas.push((inicio, tam));
        inicio += tam;
    }
    Ok(faixas)
}

/// O plano de blocos de uma imagem `largura × altura` num dispositivo cuja textura máxima é
/// `limite_textura`, com `margem` pixels de vizinhança (ver [`margem_necessaria`]). A ordem é
/// linha por linha. Uma imagem que cabe inteira dá **um** bloco sem margem.
pub fn planejar_blocos(
    largura: u32,
    altura: u32,
    limite_textura: u32,
    margem: u32,
) -> Result<Vec<Bloco>, ErroExportacao> {
    validar_tamanho(largura, altura)?;
    let margem = arredonda_para_cima(margem);
    let colunas = dividir_eixo(largura, limite_textura, margem)?;
    let linhas = dividir_eixo(altura, limite_textura, margem)?;
    let mut blocos = Vec::with_capacity(colunas.len() * linhas.len());
    for &(y, h) in &linhas {
        for &(x, l) in &colunas {
            // A margem nunca passa da borda da imagem (lá a leitura prende na borda, igual à
            // imagem inteira).
            let esq = margem.min(x);
            let dir = margem.min(largura - (x + l));
            let topo = margem.min(y);
            let base = margem.min(altura - (y + h));
            blocos.push(Bloco {
                conteudo: Retangulo {
                    x,
                    y,
                    largura: l,
                    altura: h,
                },
                alvo: Retangulo {
                    x: x - esq,
                    y: y - topo,
                    largura: l + esq + dir,
                    altura: h + topo + base,
                },
            });
        }
    }
    Ok(blocos)
}

/// A **maior altura** de imagem (até [`LIMITE_MAIOR_LADO`]) que a exportação consegue num
/// dispositivo cuja textura máxima é `limite_textura`, com a qualidade e o GTAO dados, **na largura
/// máxima** de 3840 (o pior caso: a largura também é dividida em blocos com essa margem); `None` se
/// nem a menor ([`LADO_MINIMO`]) cabe.
///
/// A margem dos blocos acompanha a **altura da imagem inteira** (o teto do raio do GTAO é
/// `0,3 · altura`) e um bloco do meio tem margem dos dois lados, então acima de certa altura a
/// margem não deixa área útil e o plano dá [`ErroExportacao::LimiteBaixoDemais`]. Com textura de
/// **2048** (o navegador e os testes) a altura máxima é **3276 px** na imagem final (GTAO sem FXAA:
/// `ceil(0,3 · 3276) + 9 = 992` de margem, `2 · 992 < 2048`) e **3246 px** com FXAA (a navegação):
/// 2160 x 3840 e 3840 x 3840 não saem, 3840 x 3276 sai. Com texturas de 4096 ou mais (o app) toda
/// altura até 3840 serve.
pub fn maior_altura_exportavel(
    limite_textura: u32,
    qualidade: &QualidadeRealista,
    oclusao_ambiente: bool,
) -> Option<u32> {
    (LADO_MINIMO..=LIMITE_MAIOR_LADO).rev().find(|&altura| {
        let margem = margem_necessaria(qualidade, oclusao_ambiente, altura);
        planejar_blocos(LIMITE_MAIOR_LADO, altura, limite_textura, margem).is_ok()
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_altura_maxima_com_textura_de_2048_e_3276() {
        let q = QualidadeRealista::imagem_final();
        assert!(!q.fxaa);
        assert_eq!(maior_altura_exportavel(2048, &q, true), Some(3276));
        // Com FXAA (a navegação) a margem tem 9 a mais: 3246.
        assert_eq!(
            maior_altura_exportavel(2048, &QualidadeRealista::navegacao(), true),
            Some(3246)
        );
        let falha = |altura| {
            let m = margem_necessaria(&q, true, altura);
            planejar_blocos(3840, altura, 2048, m)
        };
        assert!(falha(3276).is_ok());
        assert!(matches!(
            falha(3277),
            Err(ErroExportacao::LimiteBaixoDemais { limite: 2048, .. })
        ));
        // Os casos da revisão: nenhum dos dois cabe.
        assert!(falha(3840).is_err());
        // Com texturas maiores (o app) toda altura serve; sem GTAO e FXAA, também com 2048.
        assert_eq!(maior_altura_exportavel(4096, &q, true), Some(3840));
        assert_eq!(
            maior_altura_exportavel(2048, &QualidadeRealista::navegacao(), false),
            Some(3840)
        );
        // Uma textura minúscula não deixa área útil nem para a largura de 3840.
        assert_eq!(maior_altura_exportavel(64, &q, true), None);
    }

    #[test]
    fn os_tamanhos_predefinidos_sao_validos_e_o_4k_e_o_limite() {
        for (_, l, a) in TAMANHOS_PREDEFINIDOS {
            assert_eq!(validar_tamanho(l, a), Ok((l, a)));
        }
        assert_eq!(TAMANHOS_PREDEFINIDOS[3].1, LIMITE_MAIOR_LADO);
        assert!(validar_tamanho(3841, 2160).is_err());
        assert!(validar_tamanho(1920, 4000).is_err());
        assert!(validar_tamanho(8, 1080).is_err());
        assert!(validar_tamanho(1920, 0).is_err());
    }

    #[test]
    fn o_maior_lado_e_a_proporcao_dao_o_tamanho() {
        let p = ProporcaoDaImagem::Fixa(16.0 / 9.0);
        assert_eq!(tamanho_pelo_maior_lado(3840, p), Ok((3840, 2160)));
        assert_eq!(tamanho_pelo_maior_lado(1920, p), Ok((1920, 1080)));
        // Retrato: o maior lado é a altura.
        let r = ProporcaoDaImagem::Fixa(9.0 / 16.0);
        assert_eq!(tamanho_pelo_maior_lado(1920, r), Ok((1080, 1920)));
        // Quadrada e a da vista.
        assert_eq!(
            tamanho_pelo_maior_lado(1000, ProporcaoDaImagem::DaVista(1.0)),
            Ok((1000, 1000))
        );
        // Passa do limite, proporção absurda, proporção inválida.
        assert!(tamanho_pelo_maior_lado(4000, p).is_err());
        assert!(tamanho_pelo_maior_lado(1920, ProporcaoDaImagem::Fixa(400.0)).is_err());
        assert!(tamanho_pelo_maior_lado(1920, ProporcaoDaImagem::Fixa(0.0)).is_err());
        assert!(tamanho_pelo_maior_lado(1920, ProporcaoDaImagem::Fixa(f64::NAN)).is_err());
        assert!(
            tamanho_pelo_maior_lado(1920, ProporcaoDaImagem::Fixa(-1.0))
                .unwrap_err()
                .to_string()
                .contains("proporção")
        );
    }

    #[test]
    fn a_margem_acompanha_o_raio_do_gtao_e_e_multipla_de_32() {
        let mut q = QualidadeRealista::imagem_final();
        // 0,3 x 2160 = 648, mais 1 e 8: 657 -> 672.
        assert_eq!(margem_necessaria(&q, true, 2160), 672);
        assert_eq!(margem_necessaria(&q, true, 1080) % 32, 0);
        assert!(margem_necessaria(&q, true, 1080) >= 324 + 9);
        // Sem GTAO e sem FXAA não há margem; com FXAA, 9 -> 32.
        assert_eq!(margem_necessaria(&q, false, 2160), 0);
        q.fxaa = true;
        assert_eq!(margem_necessaria(&q, false, 2160), 32);
        assert_eq!(margem_necessaria(&q, true, 2160), 672);
    }

    #[test]
    fn o_teto_do_raio_do_gtao_em_pixels_encurta_a_margem_e_libera_a_altura() {
        let mut q = QualidadeRealista::imagem_final();
        let sem_teto = margem_necessaria(&q, true, 3840);
        q.teto_raio_ao_px = 96;
        // 96 + 1 + 8 = 105 -> 128, não importa a altura; imagem pequena (0,3 x 100 = 30) não muda.
        assert_eq!(margem_necessaria(&q, true, 3840), 128);
        assert_eq!(margem_necessaria(&q, true, 2160), 128);
        assert!(margem_necessaria(&q, true, 3840) < sem_teto);
        let mut curta = q;
        curta.teto_raio_ao_px = 1000;
        assert_eq!(margem_necessaria(&curta, true, 100), 64);
        // Com textura de 2048 a altura máxima sem teto fica em 3276; com o teto, qualquer uma.
        let sem = QualidadeRealista::imagem_final();
        assert_eq!(maior_altura_exportavel(2048, &sem, true), Some(3276));
        assert_eq!(
            maior_altura_exportavel(2048, &q, true),
            Some(LIMITE_MAIOR_LADO)
        );
    }

    #[test]
    fn imagem_que_cabe_e_um_bloco_sem_margem() {
        let b = planejar_blocos(1920, 1080, 2048, 672).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].conteudo, b[0].alvo);
        assert_eq!(
            b[0].conteudo,
            Retangulo {
                x: 0,
                y: 0,
                largura: 1920,
                altura: 1080
            }
        );
        // Num dispositivo grande o 4K também cabe inteiro.
        assert_eq!(planejar_blocos(3840, 2160, 8192, 672).unwrap().len(), 1);
    }

    #[test]
    fn os_conteudos_cobrem_a_imagem_sem_buraco_nem_sobreposicao() {
        for (l, a, limite, margem) in [
            (3840, 2160, 2048, 672),
            (3840, 2160, 2048, 0),
            (2560, 1440, 2048, 448),
            (1000, 3000, 1024, 160),
            (2049, 17, 2048, 32),
        ] {
            let blocos = planejar_blocos(l, a, limite, margem).unwrap();
            let mut vezes = vec![0u8; (l * a) as usize];
            for b in &blocos {
                // O alvo cabe na textura e contém o conteúdo, com a margem só onde há vizinho.
                assert!(b.alvo.largura <= limite && b.alvo.altura <= limite, "{b:?}");
                assert!(b.alvo.x <= b.conteudo.x && b.alvo.y <= b.conteudo.y);
                assert!(
                    b.alvo.x + b.alvo.largura >= b.conteudo.x + b.conteudo.largura
                        && b.alvo.y + b.alvo.altura >= b.conteudo.y + b.conteudo.altura
                );
                assert!(b.alvo.x + b.alvo.largura <= l && b.alvo.y + b.alvo.altura <= a);
                // Alinhamento com a grade de 32 das luzes.
                assert_eq!(b.alvo.x % 32, 0, "{b:?}");
                assert_eq!(b.alvo.y % 32, 0, "{b:?}");
                // Margem completa onde há imagem para ela; na borda, a margem é a que sobra.
                assert!(b.conteudo.x - b.alvo.x >= margem.min(b.conteudo.x));
                assert!(b.conteudo.y - b.alvo.y >= margem.min(b.conteudo.y));
                let (dir, base) = (
                    l - (b.conteudo.x + b.conteudo.largura),
                    a - (b.conteudo.y + b.conteudo.altura),
                );
                assert!(
                    b.alvo.x + b.alvo.largura - (b.conteudo.x + b.conteudo.largura)
                        >= margem.min(dir)
                );
                assert!(
                    b.alvo.y + b.alvo.altura - (b.conteudo.y + b.conteudo.altura)
                        >= margem.min(base)
                );
                for y in b.conteudo.y..b.conteudo.y + b.conteudo.altura {
                    for x in b.conteudo.x..b.conteudo.x + b.conteudo.largura {
                        vezes[(y * l + x) as usize] += 1;
                    }
                }
            }
            assert!(vezes.iter().all(|&v| v == 1), "{l}x{a} limite {limite}");
        }
    }

    #[test]
    fn o_4k_em_dispositivo_de_2048_usa_24_blocos() {
        let b = planejar_blocos(3840, 2160, 2048, 672).unwrap();
        // 3840: util maximo (2048 - 1344) = 704 -> 6 colunas de 640; 2160: 4 linhas de 544.
        assert_eq!(b.len(), 24);
        assert!(
            b.iter()
                .all(|b| b.alvo.largura <= 2048 && b.alvo.altura <= 2048)
        );
    }

    #[test]
    fn limite_pequeno_demais_para_a_margem_e_erro() {
        let e = planejar_blocos(3840, 2160, 1024, 672).unwrap_err();
        assert!(matches!(e, ErroExportacao::LimiteBaixoDemais { .. }));
        assert!(e.to_string().contains("1024"));
    }
}
