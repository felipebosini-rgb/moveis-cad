//! A moldura da área útil e o carimbo da prancha, desenhados na hora (nunca gravados).
//!
//! O carimbo padrão Axiordos é um quadro no canto inferior direito da área útil, com 175 mm de
//! largura (a do carimbo da NBR 10068 em A3 e A4; menor se a área útil for estreita) e quatro
//! linhas de células com os 12 campos de [`CAMPOS_DO_CARIMBO_PADRAO`]: legenda pequena no alto
//! da célula e o valor embaixo, em Liberation Sans. Os campos automáticos vêm de
//! [`valores_automaticos`]; os outros, de [`Carimbo::campos`](modelo::Carimbo). O valor maior que
//! a célula **diminui** (até 55% da altura) e, se ainda não cabe, é cortado com `...`.
//!
//! O carimbo `Bloco { nome }` usa o bloco de mesmo nome da tabela de blocos do desenho da prancha:
//! é inserido com a base no canto inferior direito da área útil (a caixa do bloco encosta nele) e
//! cada atributo (ATTDEF) recebe o valor do campo de mesma etiqueta (automático ou livre); o que
//! não tem valor fica com o padrão do bloco. Sem o bloco, nada é desenhado e sai um aviso.

use modelo::{
    CAMPOS_DO_CARIMBO_PADRAO, COR_POR_CAMADA, Camada, CampoAutomatico, Documento2D,
    ESPESSURA_POR_CAMADA, Entidade2D, Forma2D, Id, Insercao, Linha, ModeloDoCarimbo, OrigemDoCampo,
    Polilinha, Prancha, Projeto, Propriedades, Texto, Uuid, Vetor3D,
};

use crate::exibicao::Matriz2D;
use crate::exibicao::mtexto::trecho_do_texto_simples;

pub(super) const CAMADA_PAPEL: &str = "AX-PAPEL";
pub(super) const CAMADA_MOLDURA: &str = "AX-MOLDURA";
pub(super) const CAMADA_CARIMBO: &str = "AX-CARIMBO";
pub(super) const CAMADA_CARIMBO_TEXTO: &str = "AX-CARIMBO-TEXTO";

/// Largura do carimbo padrão, em mm.
pub const LARGURA_DO_CARIMBO: f64 = 175.0;
/// Área útil mínima para desenhar o carimbo padrão (largura x altura, em mm).
pub const AREA_MINIMA_DO_CARIMBO: (f64, f64) = (100.0, 70.0);

/// Altura da legenda de cada célula, em mm de papel.
const ALTURA_DA_LEGENDA: f64 = 1.8;

/// As linhas de células do carimbo padrão, de cima para baixo: altura da linha, altura do valor,
/// e `(etiqueta, largura)` de cada célula (as larguras de cada linha somam [`LARGURA_DO_CARIMBO`]).
/// Uma linha de células: altura da linha, altura do valor e as células `(etiqueta, largura)`.
type LinhaDoCarimbo = (f64, f64, &'static [(&'static str, f64)]);

const LINHAS: [LinhaDoCarimbo; 4] = [
    (16.0, 5.0, &[("PROJETO", 110.0), ("TITULO", 65.0)]),
    (12.0, 3.5, &[("CLIENTE", 65.0), ("ENDERECO", 110.0)]),
    (
        12.0,
        3.5,
        &[("RESPONSAVEL", 65.0), ("DESENHISTA", 55.0), ("FASE", 55.0)],
    ),
    (
        12.0,
        3.5,
        &[
            ("DATA", 28.0),
            ("ESCALA", 24.0),
            ("FOLHA", 24.0),
            ("REVISAO", 24.0),
            ("OBSERVACOES", 75.0),
        ],
    ),
];

/// A altura total do carimbo padrão, em mm.
pub fn altura_do_carimbo() -> f64 {
    LINHAS.iter().map(|l| l.0).sum()
}

/// O que se desenhou e o que sobrou de aviso.
pub(super) struct Moldura {
    pub documento: Documento2D,
    pub avisos: Vec<(super::CodigoDoAvisoDaPrancha, String)>,
}

struct Construtor {
    doc: Documento2D,
    n: u128,
}

impl Construtor {
    fn id(&mut self) -> Id<Entidade2D> {
        self.n += 1;
        Id::de_uuid(Uuid::from_u128(
            0xA710_0000_0000_0000_0000_0000_0000_0000 + self.n,
        ))
    }

    fn por_camada(&self, camada: &str) -> Propriedades {
        Propriedades {
            camada: camada.to_owned(),
            cor: COR_POR_CAMADA,
            espessura: ESPESSURA_POR_CAMADA,
            ..Propriedades::default()
        }
    }

    fn empurrar(&mut self, camada: &str, forma: Forma2D) {
        let id = self.id();
        let comuns = self.por_camada(camada);
        self.doc.modelo.push(Entidade2D { id, comuns, forma });
    }

    fn retangulo(&mut self, camada: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
        let mut p = Polilinha {
            fechada: true,
            ..Polilinha::default()
        };
        for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            p.acrescentar(x, y, 0.0);
        }
        self.empurrar(camada, Forma2D::Polilinha(p));
    }

    fn linha(&mut self, camada: &str, a: (f64, f64), b: (f64, f64)) {
        self.empurrar(
            camada,
            Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(a.0, a.1, 0.0),
                fim: Vetor3D::novo(b.0, b.1, 0.0),
            }),
        );
    }

    fn texto(&mut self, camada: &str, x: f64, y: f64, altura: f64, valor: &str) {
        let p = Vetor3D::novo(x, y, 0.0);
        self.empurrar(
            camada,
            Forma2D::Texto(Texto {
                posicao: p,
                ponto_alinhamento: p,
                altura,
                valor: valor.to_owned(),
                ..Texto::default()
            }),
        );
    }
}

fn camada(nome: &str, cor: i32, espessura: i32) -> Camada {
    let mut c = Camada::nova(nome);
    c.cor = cor;
    c.espessura = espessura;
    c
}

/// A largura de `texto` em altura 1 (a do texto simples é proporcional à altura).
fn largura_unitaria(texto: &str) -> f64 {
    let t = Texto {
        altura: 1.0,
        valor: texto.to_owned(),
        ..Texto::default()
    };
    trecho_do_texto_simples(&t).largura
}

/// O texto e a altura com que `valor` cabe em `largura` mm: a altura diminui até 55% da `altura`
/// pedida; se ainda não cabe, o texto é cortado e termina em `...`. Quebra de linha vira espaço.
pub(super) fn ajustar_texto(valor: &str, altura: f64, largura: f64) -> (String, f64) {
    let limpo: String = valor
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let limpo = limpo.trim().to_owned();
    if limpo.is_empty() || largura <= 0.0 {
        return (String::new(), altura);
    }
    let w1 = largura_unitaria(&limpo);
    if w1 * altura <= largura {
        return (limpo, altura);
    }
    let minima = altura * 0.55;
    if w1 * minima <= largura {
        return (limpo, largura / w1);
    }
    // Corta por busca binária no número de letras.
    let letras: Vec<char> = limpo.chars().collect();
    let (mut a, mut b) = (0usize, letras.len());
    while a < b {
        let meio = (a + b).div_ceil(2);
        let tentativa: String = letras[..meio].iter().collect::<String>() + "...";
        if largura_unitaria(&tentativa) * minima <= largura {
            a = meio;
        } else {
            b = meio - 1;
        }
    }
    let cortado: String = letras[..a].iter().collect::<String>() + "...";
    (cortado, minima)
}

/// Desenha a moldura da área útil, o contorno do papel e o carimbo. `valores` são os valores
/// automáticos; `hoje` já entrou neles.
pub(super) fn desenhar(
    projeto: &Projeto,
    prancha_id: Id<Prancha>,
    prancha: &Prancha,
    do_desenho: &Documento2D,
    hoje: &str,
) -> Moldura {
    let mut doc = Documento2D::novo();
    // As tabelas do desenho da prancha (o bloco do carimbo da empresa precisa delas).
    doc.camadas = do_desenho.camadas.clone();
    doc.tipos_linha = do_desenho.tipos_linha.clone();
    doc.estilos_texto = do_desenho.estilos_texto.clone();
    doc.estilos_cota = do_desenho.estilos_cota.clone();
    doc.blocos = do_desenho.blocos.clone();
    for c in [
        camada(CAMADA_PAPEL, 8, 13),
        camada(CAMADA_MOLDURA, 7, 50),
        camada(CAMADA_CARIMBO, 7, 25),
        camada(CAMADA_CARIMBO_TEXTO, 7, 18),
    ] {
        if doc.camada(&c.nome).is_none() {
            doc.camadas.push(c);
        }
    }
    let mut b = Construtor { doc, n: 0 };
    let mut avisos = Vec::new();
    let (largura, altura) = prancha.formato.dimensoes();
    let [x0, y0, x1, y1] = prancha.area_util();
    b.retangulo(CAMADA_PAPEL, 0.0, 0.0, largura, altura);
    b.retangulo(CAMADA_MOLDURA, x0, y0, x1, y1);

    let valores = valores_automaticos_do(projeto, prancha_id, hoje);
    match &prancha.carimbo.modelo {
        ModeloDoCarimbo::AxiordosPadrao => {
            let (lu, au) = (x1 - x0, y1 - y0);
            if lu < AREA_MINIMA_DO_CARIMBO.0 || au < AREA_MINIMA_DO_CARIMBO.1 {
                avisos.push((
                    super::CodigoDoAvisoDaPrancha::CarimboNaoCabe,
                    format!(
                        "A área útil ({lu:.0} x {au:.0} mm) é pequena demais para o carimbo \
                         (mínimo {:.0} x {:.0} mm): o carimbo não foi desenhado.",
                        AREA_MINIMA_DO_CARIMBO.0, AREA_MINIMA_DO_CARIMBO.1
                    ),
                ));
            } else {
                carimbo_padrao(&mut b, prancha, &valores, x0, y0, x1, y1);
            }
        }
        ModeloDoCarimbo::Bloco { nome } => {
            carimbo_de_bloco(
                &mut b,
                prancha,
                &valores,
                nome,
                [x0, y0, x1, y1],
                &mut avisos,
            );
        }
    }
    Moldura {
        documento: b.doc,
        avisos,
    }
}

fn valores_automaticos_do(
    projeto: &Projeto,
    prancha: Id<Prancha>,
    hoje: &str,
) -> Vec<(CampoAutomatico, String)> {
    modelo::valores_automaticos(projeto.vista(), prancha, hoje).unwrap_or_default()
}

/// O valor do campo de `etiqueta`: automático ou livre.
fn valor_do_campo(
    prancha: &Prancha,
    valores: &[(CampoAutomatico, String)],
    etiqueta: &str,
) -> Option<String> {
    if let Some(c) = CampoAutomatico::da_etiqueta(etiqueta) {
        return valores
            .iter()
            .find(|(k, _)| *k == c)
            .map(|(_, v)| v.clone());
    }
    prancha.carimbo.campos.get(etiqueta).cloned()
}

fn carimbo_padrao(
    b: &mut Construtor,
    prancha: &Prancha,
    valores: &[(CampoAutomatico, String)],
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) {
    let largura = LARGURA_DO_CARIMBO.min(x1 - x0);
    let fator = largura / LARGURA_DO_CARIMBO;
    let altura = altura_do_carimbo().min(y1 - y0);
    let (cx0, cy0) = (x1 - largura, y0);
    b.retangulo(CAMADA_CARIMBO, cx0, cy0, x1, cy0 + altura);
    let mut topo = cy0 + altura;
    for (h, altura_do_valor, celulas) in LINHAS {
        let base = topo - h;
        if base > cy0 + 1e-9 {
            b.linha(CAMADA_CARIMBO, (cx0, base), (x1, base));
        }
        let mut x = cx0;
        for (k, (etiqueta, w)) in celulas.iter().enumerate() {
            let w = w * fator;
            if k > 0 {
                b.linha(CAMADA_CARIMBO, (x, base), (x, topo));
            }
            let campo = CAMPOS_DO_CARIMBO_PADRAO
                .iter()
                .find(|c| c.etiqueta == *etiqueta);
            if let Some(campo) = campo {
                // A legenda no alto da célula.
                b.texto(
                    CAMADA_CARIMBO_TEXTO,
                    x + 1.0,
                    topo - 1.0 - ALTURA_DA_LEGENDA,
                    ALTURA_DA_LEGENDA,
                    campo.rotulo,
                );
                let valor = match campo.origem {
                    OrigemDoCampo::Automatico(c) => valores
                        .iter()
                        .find(|(k, _)| *k == c)
                        .map(|(_, v)| v.clone()),
                    OrigemDoCampo::Livre => prancha.carimbo.campos.get(campo.etiqueta).cloned(),
                }
                .unwrap_or_default();
                let (texto, alt) = ajustar_texto(&valor, altura_do_valor, w - 2.0);
                if !texto.is_empty() {
                    b.texto(CAMADA_CARIMBO_TEXTO, x + 1.0, base + 2.0, alt, &texto);
                }
            }
            x += w;
        }
        topo = base;
    }
}

fn carimbo_de_bloco(
    b: &mut Construtor,
    prancha: &Prancha,
    valores: &[(CampoAutomatico, String)],
    nome: &str,
    area_util: [f64; 4],
    avisos: &mut Vec<(super::CodigoDoAvisoDaPrancha, String)>,
) {
    let [x0, y0, x1, y1] = area_util;
    let Some(bloco) = b.doc.bloco(nome).cloned() else {
        avisos.push((
            super::CodigoDoAvisoDaPrancha::CarimboSemBloco,
            format!(
                "O carimbo pede o bloco «{nome}», que não existe no desenho da prancha: o \
                 carimbo não foi desenhado."
            ),
        ));
        return;
    };
    // A caixa do bloco inserido na origem, para encostá-la no canto inferior direito.
    let sonda = Insercao {
        nome_bloco: bloco.nome.clone(),
        ..Insercao::default()
    };
    let mut medida = Documento2D::novo();
    medida.blocos = b.doc.blocos.clone();
    medida.modelo.push(Entidade2D {
        id: Id::de_uuid(Uuid::from_u128(1)),
        comuns: Propriedades::default(),
        forma: Forma2D::Insercao(sonda),
    });
    let Some(caixa) = crate::documento::limites(&medida) else {
        avisos.push((
            super::CodigoDoAvisoDaPrancha::CarimboSemBloco,
            format!("O bloco «{nome}» do carimbo está vazio: o carimbo não foi desenhado."),
        ));
        return;
    };
    // O bloco não encolhe como o carimbo padrão: se é maior que a área útil, sai das margens
    // (e talvez do papel). É desenhado mesmo assim (é o carimbo da empresa, e esconder o que o
    // usuário pôs seria pior), com o aviso.
    let (largura, altura) = (caixa.max.x - caixa.min.x, caixa.max.y - caixa.min.y);
    let (lu, au) = (x1 - x0, y1 - y0);
    if largura > lu + 1e-6 || altura > au + 1e-6 {
        avisos.push((
            super::CodigoDoAvisoDaPrancha::CarimboNaoCabe,
            format!(
                "O bloco «{nome}» do carimbo ({largura:.0} x {altura:.0} mm) é maior que a área \
                 útil ({lu:.0} x {au:.0} mm): foi desenhado encostado no canto inferior direito e \
                 sai das margens."
            ),
        ));
    }
    let posicao = Vetor3D::novo(x1 - caixa.max.x, y0 - caixa.min.y, 0.0);
    let m = Matriz2D::da_insercao(bloco.ponto_base, posicao, Vetor3D::novo(1.0, 1.0, 1.0), 0.0);
    let mut insercao = Insercao {
        nome_bloco: bloco.nome.clone(),
        posicao,
        ..Insercao::default()
    };
    let mut atributos = 0usize;
    for e in &bloco.entidades {
        let Forma2D::DefinicaoAtributo(def) = &e.forma else {
            continue;
        };
        atributos += 1;
        let mut texto = def.texto.clone();
        if let Some(v) = valor_do_campo(prancha, valores, &def.etiqueta) {
            texto.valor = v;
        }
        // Os atributos ficam nas coordenadas de quem insere.
        let p = m.aplicar(modelo::Ponto2D::novo(texto.posicao.x, texto.posicao.y));
        texto.posicao = Vetor3D::novo(p.x, p.y, texto.posicao.z);
        let a = m.aplicar(modelo::Ponto2D::novo(
            texto.ponto_alinhamento.x,
            texto.ponto_alinhamento.y,
        ));
        texto.ponto_alinhamento = Vetor3D::novo(a.x, a.y, texto.ponto_alinhamento.z);
        insercao.atributos.push(modelo::Atributo {
            comuns: e.comuns.clone(),
            texto,
            etiqueta: def.etiqueta.clone(),
            opcoes: def.opcoes,
        });
    }
    if atributos == 0 {
        avisos.push((
            super::CodigoDoAvisoDaPrancha::CarimboSemBloco,
            format!(
                "O bloco «{nome}» do carimbo não tem atributos: foi desenhado como está, sem \
                 os campos do projeto."
            ),
        ));
    }
    b.empurrar(CAMADA_CARIMBO, Forma2D::Insercao(insercao));
}
