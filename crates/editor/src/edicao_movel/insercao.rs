//! **Inserir pela elevação** (PR B): as ferramentas da faixa (Selecionar, Vertical, Horizontal,
//! Prateleira, Distribuir igual), os vãos livres como a elevação os mostra, a peça-fantasma na
//! posição do cursor, os campos Abaixo/Acima (Esquerda/Direita) e os limites que recusam uma
//! posição sem folga. **Sem tela e sem janela**: o pacote `app` só traduz mouse, teclado e
//! texto digitado em chamadas da [`Sessao`](crate::Sessao).
//!
//! # Sistemas de coordenadas e posição
//!
//! Os vãos vêm do motor (`chapas::geometria_dos_vaos`, no sistema do móvel) e são levados para
//! o desenho `(h, v)` da frontal pela origem dela (`h = x - origem.0`, `v = z - origem.1`).
//!
//! A posição de uma peça nova dentro do vão é a medida **livre** da primeira parte:
//! **abaixo** (prateleira e divisória horizontal) ou **à esquerda** (divisória vertical), do
//! piso ou da lateral do vão até a face mais próxima da chapa. A outra distância (**acima** ou
//! **à direita**) é o que sobra: `extensão - espessura - primeira`. O cursor fica no **meio** da
//! chapa-fantasma, e a medida do clique é arredondada a 1 mm.
//!
//! # Limites
//!
//! Cada lado da chapa precisa de pelo menos [`FOLGA_MINIMA`] livres, e o vão precisa caber os
//! dois lados e a chapa. Fora disso a ação é recusada com uma frase que diz a medida, o
//! limite e a faixa que vale ([`conferir_posicao`]), sem mudar nada.

use chapas::GeometriaDoVao;
use modelo::{Medida, Sentido};

use crate::movel::ErroEdicao;

/// A folga mínima, livre, de cada lado de uma divisória ou prateleira nova: 10 mm. (Decisão de
/// leitura: abaixo disso a parte não serve para nada e a chapa quase encosta na outra.)
pub const FOLGA_MINIMA: Medida = Medida::de_decimos(100);

/// Um retângulo no desenho: canto mínimo e canto máximo `(h, v)`, em mm.
pub type Retangulo = ((f64, f64), (f64, f64));

/// A ferramenta da faixa da edição do móvel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FerramentaDaElevacao {
    /// O comportamento do PR A: o clique escolhe uma chapa.
    #[default]
    Selecionar,
    /// Divisória vertical: o vão vira duas partes lado a lado, a da esquerda fixa.
    Vertical,
    /// Divisória horizontal: o vão vira duas partes, em cima e embaixo, a de baixo fixa.
    Horizontal,
    /// Prateleira fixa, a medida é o vão livre embaixo dela.
    Prateleira,
    /// Todas as partes da divisão do vão ficam iguais.
    Distribuir,
}

impl FerramentaDaElevacao {
    /// Todas, na ordem da faixa.
    pub const TODAS: [FerramentaDaElevacao; 5] = [
        FerramentaDaElevacao::Selecionar,
        FerramentaDaElevacao::Vertical,
        FerramentaDaElevacao::Horizontal,
        FerramentaDaElevacao::Prateleira,
        FerramentaDaElevacao::Distribuir,
    ];

    /// O texto do botão da faixa.
    pub const fn nome(self) -> &'static str {
        match self {
            FerramentaDaElevacao::Selecionar => "Selecionar",
            FerramentaDaElevacao::Vertical => "Vertical",
            FerramentaDaElevacao::Horizontal => "Horizontal",
            FerramentaDaElevacao::Prateleira => "Prateleira",
            FerramentaDaElevacao::Distribuir => "Distribuir igual",
        }
    }

    /// A posição na faixa (0 = Selecionar).
    pub fn indice(self) -> usize {
        Self::TODAS.iter().position(|f| *f == self).unwrap_or(0)
    }

    /// A ferramenta da posição `i` da faixa; `None` fora dela.
    pub fn do_indice(i: usize) -> Option<Self> {
        Self::TODAS.get(i).copied()
    }

    /// Insere alguma coisa no vão (todas menos Selecionar).
    pub const fn e_de_insercao(self) -> bool {
        !matches!(self, FerramentaDaElevacao::Selecionar)
    }

    /// Pede uma medida (os campos): a posição da peça nova dentro do vão.
    pub const fn tem_medida(self) -> bool {
        matches!(
            self,
            FerramentaDaElevacao::Vertical
                | FerramentaDaElevacao::Horizontal
                | FerramentaDaElevacao::Prateleira
        )
    }

    /// Os rótulos dos dois campos: `(primeiro, segundo)`. `None` se a ferramenta não tem medida.
    pub const fn rotulos(self) -> Option<(&'static str, &'static str)> {
        match self {
            FerramentaDaElevacao::Vertical => Some(("Esquerda", "Direita")),
            FerramentaDaElevacao::Horizontal | FerramentaDaElevacao::Prateleira => {
                Some(("Abaixo", "Acima"))
            }
            FerramentaDaElevacao::Selecionar | FerramentaDaElevacao::Distribuir => None,
        }
    }

    /// O sentido da divisória das ferramentas que dividem o vão.
    pub const fn sentido(self) -> Option<Sentido> {
        match self {
            FerramentaDaElevacao::Vertical => Some(Sentido::Vertical),
            FerramentaDaElevacao::Horizontal => Some(Sentido::Horizontal),
            _ => None,
        }
    }

    /// A dica de uso, para o rodapé da faixa.
    pub const fn dica(self) -> &'static str {
        match self {
            FerramentaDaElevacao::Selecionar => {
                "Clique numa chapa para escolher; Ctrl soma, Shift alterna."
            }
            FerramentaDaElevacao::Vertical => {
                "Clique no vão para pôr a divisória vertical onde está o cursor, ou digite a \
                 medida e tecle Enter. Ctrl+clique escolhe vários vãos."
            }
            FerramentaDaElevacao::Horizontal => {
                "Clique no vão para pôr a divisória horizontal onde está o cursor, ou digite a \
                 medida e tecle Enter. Ctrl+clique escolhe vários vãos."
            }
            FerramentaDaElevacao::Prateleira => {
                "Clique no vão para pôr a prateleira onde está o cursor, ou digite a medida e \
                 tecle Enter. Ctrl+clique escolhe vários vãos."
            }
            FerramentaDaElevacao::Distribuir => {
                "Clique num vão de uma divisão para deixar todas as partes iguais. Ctrl+clique \
                 escolhe vários vãos."
            }
        }
    }
}

/// Qual dos dois campos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lado {
    /// Abaixo (prateleira e horizontal) ou esquerda (vertical).
    Primeiro,
    /// Acima (prateleira e horizontal) ou direita (vertical).
    Segundo,
}

/// Uma medida digitada num dos campos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub lado: Lado,
    pub medida: Medida,
}

/// O texto de uma medida para o campo: milímetros, com vírgula e só as casas que existem
/// (`291`, `291,5`).
pub fn texto_da_medida(m: Medida) -> String {
    let mut t = format!("{:.1}", m.mm());
    if t.ends_with(".0") {
        t.truncate(t.len() - 2);
    }
    t.replace('.', ",")
}

/// A posição de uma peça nova é válida? `extensao` é a largura (vertical) ou a altura
/// (horizontal e prateleira) do vão livre, `espessura` a da chapa da caixa e `primeira` a
/// medida livre abaixo ou à esquerda. A recusa é [`ErroEdicao::ForaDosLimites`], com a frase.
/// As outras ferramentas não têm posição e passam.
pub fn conferir_posicao(
    ferramenta: FerramentaDaElevacao,
    extensao: Medida,
    espessura: Medida,
    primeira: Medida,
) -> Result<(), ErroEdicao> {
    let Some((rotulo_1, rotulo_2)) = ferramenta.rotulos() else {
        return Ok(());
    };
    let (dimensao, peca, item) = match ferramenta {
        FerramentaDaElevacao::Vertical => ("de largura", "a divisória", "divisória"),
        FerramentaDaElevacao::Prateleira => ("de altura", "a prateleira", "prateleira"),
        _ => ("de altura", "a divisória", "divisória"),
    };
    let menor_vao = FOLGA_MINIMA + FOLGA_MINIMA + espessura;
    if extensao < menor_vao {
        return Err(ErroEdicao::ForaDosLimites(format!(
            "o vão tem só {extensao} {dimensao}: pequeno demais para uma {item} de \
             {espessura} (precisa de pelo menos {menor_vao})"
        )));
    }
    let segunda = extensao - espessura - primeira;
    let maximo = extensao - espessura - FOLGA_MINIMA;
    if primeira < FOLGA_MINIMA {
        return Err(ErroEdicao::ForaDosLimites(format!(
            "{peca} deixaria só {primeira} em \"{rotulo_1}\": o mínimo é {FOLGA_MINIMA}; neste vão \
             o campo \"{rotulo_1}\" vai de {FOLGA_MINIMA} a {maximo}"
        )));
    }
    if segunda < FOLGA_MINIMA {
        return Err(ErroEdicao::ForaDosLimites(format!(
            "{peca} (chapa de {espessura}) nessa posição deixaria só {segunda} em \
             \"{rotulo_2}\": o mínimo é {FOLGA_MINIMA}; neste vão o campo \"{rotulo_1}\" vai de \
             {FOLGA_MINIMA} a {maximo}"
        )));
    }
    Ok(())
}

/// Um vão livre como a elevação o mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct VaoNaElevacao {
    /// O número de nó do vão.
    pub no: u32,
    /// A posição do trecho a que o vão pertence.
    pub trecho: usize,
    /// Canto mínimo do vão em `(h, v)` do desenho, em mm.
    pub min: (f64, f64),
    /// Canto máximo do vão em `(h, v)` do desenho, em mm.
    pub max: (f64, f64),
    /// A largura livre do vão (exata, como o motor a calculou).
    pub largura: Medida,
    /// A altura livre do vão.
    pub altura: Medida,
    /// A espessura da chapa da caixa (a da divisória e a da prateleira).
    pub espessura: Medida,
}

impl VaoNaElevacao {
    /// Os vãos **livres** do trecho `trecho`, com extensão positiva, levados ao desenho pela
    /// `origem` da frontal ([`cad2d::vistas::FrontalDeEdicao::origem`]). Os vãos divididos não
    /// entram: a elevação só deixa escolher a folha da árvore.
    pub fn do_trecho(
        geometrias: &[GeometriaDoVao],
        trecho: usize,
        origem: (f64, f64),
    ) -> Vec<VaoNaElevacao> {
        geometrias
            .iter()
            .filter(|g| g.livre && g.trecho == trecho)
            .filter_map(|g| {
                let largura = g.x.1 - g.x.0;
                let altura = g.z.1 - g.z.0;
                if largura <= Medida::ZERO || altura <= Medida::ZERO {
                    return None;
                }
                let min = (g.x.0.mm() - origem.0, g.z.0.mm() - origem.1);
                let max = (g.x.1.mm() - origem.0, g.z.1.mm() - origem.1);
                [min.0, min.1, max.0, max.1]
                    .iter()
                    .all(|v| v.is_finite())
                    .then_some(VaoNaElevacao {
                        no: g.no,
                        trecho: g.trecho,
                        min,
                        max,
                        largura,
                        altura,
                        espessura: g.espessura,
                    })
            })
            .collect()
    }

    /// O retângulo do vão no desenho.
    pub fn retangulo(&self) -> Retangulo {
        (self.min, self.max)
    }

    /// A distância do ponto ao vão (0 dentro dele, borda incluída), em mm.
    fn distancia(&self, ponto: (f64, f64)) -> f64 {
        let dh = (self.min.0 - ponto.0).max(ponto.0 - self.max.0).max(0.0);
        let dv = (self.min.1 - ponto.1).max(ponto.1 - self.max.1).max(0.0);
        dh.hypot(dv)
    }

    /// A extensão do vão no eixo em que a ferramenta mede: a largura na vertical, a altura nas
    /// outras.
    pub fn extensao(&self, ferramenta: FerramentaDaElevacao) -> Medida {
        if ferramenta == FerramentaDaElevacao::Vertical {
            self.largura
        } else {
            self.altura
        }
    }

    /// A medida livre abaixo (ou à esquerda) para a chapa ficar com o **meio** no `ponto`,
    /// arredondada a 1 mm. Ponto que não é finito vale zero.
    pub fn primeira_no_ponto(&self, ferramenta: FerramentaDaElevacao, ponto: (f64, f64)) -> Medida {
        let (coordenada, inicio) = if ferramenta == FerramentaDaElevacao::Vertical {
            (ponto.0, self.min.0)
        } else {
            (ponto.1, self.min.1)
        };
        let livre = coordenada - inicio - self.espessura.mm() / 2.0;
        Medida::de_mm(livre.round()).unwrap_or(Medida::ZERO)
    }

    /// A medida livre abaixo (ou à esquerda) que a entrada digitada pede neste vão.
    pub fn primeira_da_entrada(&self, ferramenta: FerramentaDaElevacao, e: Entrada) -> Medida {
        match e.lado {
            Lado::Primeiro => e.medida,
            Lado::Segundo => self.extensao(ferramenta) - self.espessura - e.medida,
        }
    }

    /// As duas distâncias livres da chapa às faces do vão: `(abaixo, acima)` ou
    /// `(esquerda, direita)`.
    pub fn distancias(
        &self,
        ferramenta: FerramentaDaElevacao,
        primeira: Medida,
    ) -> (Medida, Medida) {
        (
            primeira,
            self.extensao(ferramenta) - self.espessura - primeira,
        )
    }

    /// Confere a posição (ver [`conferir_posicao`]).
    pub fn conferir(
        &self,
        ferramenta: FerramentaDaElevacao,
        primeira: Medida,
    ) -> Result<(), ErroEdicao> {
        conferir_posicao(
            ferramenta,
            self.extensao(ferramenta),
            self.espessura,
            primeira,
        )
    }

    /// O retângulo da chapa-fantasma no desenho, com `primeira` livres abaixo ou à esquerda.
    pub fn retangulo_da_peca(
        &self,
        ferramenta: FerramentaDaElevacao,
        primeira: Medida,
    ) -> Retangulo {
        let (p, e) = (primeira.mm(), self.espessura.mm());
        if ferramenta == FerramentaDaElevacao::Vertical {
            (
                (self.min.0 + p, self.min.1),
                (self.min.0 + p + e, self.max.1),
            )
        } else {
            (
                (self.min.0, self.min.1 + p),
                (self.max.0, self.min.1 + p + e),
            )
        }
    }
}

/// O vão livre sob o `ponto` `(h, v)` do desenho, com `tolerancia` em mm (negativa ou não
/// finita vale 0): o que contém o ponto (borda incluída) ou, se nenhum, o mais perto dentro da
/// tolerância. Ponto que não é finito não acha nada. Empate vai para o de menor número de nó.
pub fn vao_sob(
    vaos: &[VaoNaElevacao],
    ponto: (f64, f64),
    tolerancia: f64,
) -> Option<&VaoNaElevacao> {
    if !(ponto.0.is_finite() && ponto.1.is_finite()) {
        return None;
    }
    let tol = if tolerancia.is_finite() && tolerancia > 0.0 {
        tolerancia
    } else {
        0.0
    };
    vaos.iter()
        .map(|v| (v.distancia(ponto), v))
        .filter(|(d, _)| *d <= tol)
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.no.cmp(&b.1.no)))
        .map(|(_, v)| v)
}

/// A peça-fantasma: onde a chapa nova ficaria.
#[derive(Clone, Debug, PartialEq)]
pub struct Fantasma {
    /// O vão em que ela entraria.
    pub no: u32,
    pub ferramenta: FerramentaDaElevacao,
    /// O retângulo dela no desenho.
    pub retangulo: Retangulo,
    /// A posição respeita os limites? (A tela desenha de outra cor se não.)
    pub valido: bool,
}

/// O que a elevação desenha por cima da frontal para a inserção: o vão sob o mouse, os vãos
/// escolhidos com Ctrl+clique e a peça-fantasma.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RealceDeInsercao {
    pub sob_o_mouse: Option<Retangulo>,
    pub escolhidos: Vec<Retangulo>,
    pub fantasma: Option<Fantasma>,
}

impl RealceDeInsercao {
    /// Não há nada a desenhar.
    pub fn esta_vazio(&self) -> bool {
        self.sob_o_mouse.is_none() && self.escolhidos.is_empty() && self.fantasma.is_none()
    }
}

/// O que os campos da faixa mostram.
#[derive(Clone, Debug, PartialEq)]
pub struct CamposDaElevacao {
    pub ferramenta: FerramentaDaElevacao,
    /// Os rótulos dos campos; `None` na ferramenta sem medida.
    pub rotulos: Option<(&'static str, &'static str)>,
    /// O que cada campo mostra (vazio sem vão alvo).
    pub textos: (String, String),
    /// O campo que a pessoa digitou (o outro foi calculado). `None`: os dois vêm do cursor.
    pub digitando: Option<Lado>,
    /// A posição mostrada respeita os limites?
    pub valido: bool,
    /// O que dizer embaixo: a dica da ferramenta ou o porquê de a posição estar recusada.
    pub dica: String,
    /// Quantos vãos estão escolhidos com Ctrl+clique (o botão "Aplicar às selecionadas").
    pub escolhidos: usize,
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Medida;

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    fn geo(no: u32, trecho: usize, livre: bool, x: (f64, f64), z: (f64, f64)) -> GeometriaDoVao {
        GeometriaDoVao {
            no,
            trecho,
            livre,
            x: (mm(x.0), mm(x.1)),
            y: (mm(0.0), mm(500.0)),
            z: (mm(z.0), mm(z.1)),
            espessura: mm(18.0),
        }
    }

    /// Um vão de 600 x 700 mm com o canto no desenho em (18, 100).
    fn vao() -> VaoNaElevacao {
        let g = [geo(7, 0, true, (118.0, 718.0), (200.0, 900.0))];
        VaoNaElevacao::do_trecho(&g, 0, (100.0, 100.0)).remove(0)
    }

    #[test]
    fn so_os_vaos_livres_do_trecho_com_extensao_e_na_origem_do_desenho() {
        let g = [
            geo(0, 0, false, (0.0, 1000.0), (0.0, 800.0)),
            geo(1, 0, true, (0.0, 400.0), (0.0, 800.0)),
            geo(2, 1, true, (400.0, 1000.0), (0.0, 800.0)),
            geo(3, 0, true, (0.0, 0.0), (0.0, 800.0)),
            geo(4, 0, true, (0.0, 10.0), (500.0, 400.0)),
        ];
        let a = VaoNaElevacao::do_trecho(&g, 0, (0.0, 0.0));
        assert_eq!(a.iter().map(|v| v.no).collect::<Vec<_>>(), vec![1]);
        let b = VaoNaElevacao::do_trecho(&g, 1, (400.0, 0.0));
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].min, (0.0, 0.0));
        assert_eq!(b[0].max, (600.0, 800.0));
        assert_eq!(b[0].largura, mm(600.0));
        let v = vao();
        assert_eq!((v.min, v.max), ((18.0, 100.0), (618.0, 800.0)));
        assert_eq!(v.retangulo(), ((18.0, 100.0), (618.0, 800.0)));
    }

    #[test]
    fn vao_sob_acha_o_que_contem_o_ponto_ou_o_mais_perto_na_tolerancia() {
        let g = [
            geo(1, 0, true, (0.0, 400.0), (0.0, 800.0)),
            geo(2, 0, true, (418.0, 1000.0), (0.0, 800.0)),
        ];
        let vaos = VaoNaElevacao::do_trecho(&g, 0, (0.0, 0.0));
        assert_eq!(vao_sob(&vaos, (200.0, 400.0), 0.0).map(|v| v.no), Some(1));
        assert_eq!(vao_sob(&vaos, (700.0, 400.0), 0.0).map(|v| v.no), Some(2));
        // Borda incluída.
        assert_eq!(vao_sob(&vaos, (400.0, 0.0), 0.0).map(|v| v.no), Some(1));
        // Na divisória (a espessura entre os dois): só com tolerância, e o mais perto vence.
        assert!(vao_sob(&vaos, (409.0, 400.0), 0.0).is_none());
        assert_eq!(vao_sob(&vaos, (409.0, 400.0), 10.0).map(|v| v.no), Some(1));
        assert_eq!(vao_sob(&vaos, (412.0, 400.0), 10.0).map(|v| v.no), Some(2));
        // Fora de tudo; tolerância hostil; ponto que não é finito.
        assert!(vao_sob(&vaos, (-50.0, 400.0), 10.0).is_none());
        assert!(vao_sob(&vaos, (409.0, 400.0), -5.0).is_none());
        assert!(vao_sob(&vaos, (409.0, 400.0), f64::NAN).is_none());
        assert!(vao_sob(&vaos, (f64::NAN, 1.0), 5.0).is_none());
        assert!(vao_sob(&[], (1.0, 1.0), 5.0).is_none());
    }

    #[test]
    fn o_cursor_e_o_meio_da_chapa_e_a_medida_arredonda_a_1_mm() {
        let v = vao();
        let p = FerramentaDaElevacao::Prateleira;
        // Cursor a 300 mm do piso do vão (v = 100 + 300): a chapa de 18 fica com o meio ali,
        // 291 mm livres embaixo e 700 - 18 - 291 = 391 em cima.
        assert_eq!(v.primeira_no_ponto(p, (300.0, 400.0)), mm(291.0));
        assert_eq!(v.distancias(p, mm(291.0)), (mm(291.0), mm(391.0)));
        // 300,4 -> 291,4 -> 291; 300,6 -> 291,6 -> 292.
        assert_eq!(v.primeira_no_ponto(p, (300.0, 400.4)), mm(291.0));
        assert_eq!(v.primeira_no_ponto(p, (300.0, 400.6)), mm(292.0));
        // Na vertical é o eixo h, a partir da lateral esquerda do vão (h = 18).
        let vert = FerramentaDaElevacao::Vertical;
        assert_eq!(v.primeira_no_ponto(vert, (318.0, 400.0)), mm(291.0));
        assert_eq!(v.distancias(vert, mm(291.0)), (mm(291.0), mm(291.0)));
        assert_eq!(v.primeira_no_ponto(p, (f64::NAN, f64::NAN)), Medida::ZERO);
    }

    #[test]
    fn a_entrada_do_segundo_campo_vira_a_do_primeiro() {
        let v = vao();
        let p = FerramentaDaElevacao::Horizontal;
        let abaixo = Entrada {
            lado: Lado::Primeiro,
            medida: mm(250.0),
        };
        let acima = Entrada {
            lado: Lado::Segundo,
            medida: mm(250.0),
        };
        assert_eq!(v.primeira_da_entrada(p, abaixo), mm(250.0));
        // 700 de altura - 18 de chapa - 250 em cima = 432 embaixo.
        assert_eq!(v.primeira_da_entrada(p, acima), mm(432.0));
        // Na vertical a extensão é a largura (600).
        let esquerda = FerramentaDaElevacao::Vertical;
        assert_eq!(v.primeira_da_entrada(esquerda, acima), mm(332.0));
    }

    #[test]
    fn o_retangulo_da_peca_fica_no_vao_com_a_espessura() {
        let v = vao();
        let r = v.retangulo_da_peca(FerramentaDaElevacao::Prateleira, mm(291.0));
        assert_eq!(r, ((18.0, 391.0), (618.0, 409.0)));
        let r = v.retangulo_da_peca(FerramentaDaElevacao::Vertical, mm(291.0));
        assert_eq!(r, ((309.0, 100.0), (327.0, 800.0)));
    }

    #[test]
    fn limites_dizem_a_medida_o_minimo_e_a_faixa() {
        let (e, h) = (mm(18.0), mm(700.0));
        let p = FerramentaDaElevacao::Prateleira;
        assert!(conferir_posicao(p, h, e, mm(300.0)).is_ok());
        // Nos extremos que valem: 10 embaixo e 10 em cima (700 - 18 - 10 = 672).
        assert!(conferir_posicao(p, h, e, mm(10.0)).is_ok());
        assert!(conferir_posicao(p, h, e, mm(672.0)).is_ok());
        let embaixo = conferir_posicao(p, h, e, mm(9.0)).unwrap_err().to_string();
        assert!(
            embaixo.contains("9 mm") && embaixo.contains("\"Abaixo\""),
            "{embaixo}"
        );
        assert!(embaixo.contains("10 mm a 672 mm"), "{embaixo}");
        // A chapa não cabe em cima: sobrariam 8 mm.
        let em_cima = conferir_posicao(p, h, e, mm(674.0))
            .unwrap_err()
            .to_string();
        assert!(
            em_cima.contains("8 mm") && em_cima.contains("\"Acima\""),
            "{em_cima}"
        );
        assert!(em_cima.contains("18 mm"), "{em_cima}");
        // Posição negativa ou além do vão.
        assert!(conferir_posicao(p, h, e, mm(-5.0)).is_err());
        assert!(conferir_posicao(p, h, e, mm(5000.0)).is_err());
        // Vão pequeno demais para a chapa e as duas folgas (10 + 18 + 10 = 38).
        let pequeno = conferir_posicao(p, mm(37.0), e, mm(10.0))
            .unwrap_err()
            .to_string();
        assert!(pequeno.contains("só 37 mm de altura"), "{pequeno}");
        assert!(pequeno.contains("38 mm"), "{pequeno}");
        assert!(conferir_posicao(p, mm(38.0), e, mm(10.0)).is_ok());
        // Na vertical os rótulos e a dimensão mudam.
        let v = conferir_posicao(FerramentaDaElevacao::Vertical, mm(30.0), e, mm(10.0))
            .unwrap_err()
            .to_string();
        assert!(v.contains("de largura") && v.contains("divisória"), "{v}");
        let v = conferir_posicao(FerramentaDaElevacao::Vertical, h, e, mm(2.0))
            .unwrap_err()
            .to_string();
        assert!(v.contains("\"Esquerda\""), "{v}");
        // Sem medida (Selecionar, Distribuir) nada a conferir.
        assert!(conferir_posicao(FerramentaDaElevacao::Distribuir, mm(1.0), e, mm(-1.0)).is_ok());
    }

    #[test]
    fn a_faixa_tem_cinco_ferramentas_com_rotulos_e_indice() {
        use FerramentaDaElevacao::*;
        assert_eq!(FerramentaDaElevacao::TODAS.len(), 5);
        assert_eq!(FerramentaDaElevacao::default(), Selecionar);
        for (i, f) in FerramentaDaElevacao::TODAS.iter().enumerate() {
            assert_eq!(f.indice(), i);
            assert_eq!(FerramentaDaElevacao::do_indice(i), Some(*f));
            assert!(!f.nome().is_empty() && !f.dica().is_empty());
        }
        assert_eq!(FerramentaDaElevacao::do_indice(5), None);
        assert_eq!(Vertical.rotulos(), Some(("Esquerda", "Direita")));
        assert_eq!(Horizontal.rotulos(), Some(("Abaixo", "Acima")));
        assert_eq!(Prateleira.rotulos(), Some(("Abaixo", "Acima")));
        assert_eq!(Selecionar.rotulos(), None);
        assert_eq!(Distribuir.rotulos(), None);
        assert!(!Selecionar.e_de_insercao());
        assert!(Distribuir.e_de_insercao() && !Distribuir.tem_medida());
        assert_eq!(Vertical.sentido(), Some(Sentido::Vertical));
        assert_eq!(Horizontal.sentido(), Some(Sentido::Horizontal));
        assert_eq!(Prateleira.sentido(), None);
    }

    #[test]
    fn o_texto_da_medida_usa_virgula_e_so_as_casas_que_existem() {
        assert_eq!(texto_da_medida(mm(291.0)), "291");
        assert_eq!(texto_da_medida(mm(291.5)), "291,5");
        assert_eq!(texto_da_medida(mm(-5.0)), "-5");
        assert_eq!(texto_da_medida(Medida::ZERO), "0");
    }
}
