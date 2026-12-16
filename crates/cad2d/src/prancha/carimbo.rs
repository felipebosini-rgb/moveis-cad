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
    Bloco, CAMPOS_DO_CARIMBO_PADRAO, COR_POR_CAMADA, Camada, CampoAutomatico, DefinicaoAtributo,
    Documento2D, ESPESSURA_POR_CAMADA, Entidade2D, Forma2D, Id, Insercao, Linha, ModeloDoCarimbo,
    OrigemDoCampo, Polilinha, Prancha, Projeto, Propriedades, Texto, Uuid, Vetor3D,
};

use crate::exibicao::Matriz2D;
use crate::exibicao::mtexto::trecho_do_texto_simples;
use crate::saida::dxf::fusao::mesmo_conteudo;

pub(crate) const CAMADA_PAPEL: &str = "AX-PAPEL";
pub(crate) const CAMADA_MOLDURA: &str = "AX-MOLDURA";
pub(crate) const CAMADA_CARIMBO: &str = "AX-CARIMBO";
pub(crate) const CAMADA_CARIMBO_TEXTO: &str = "AX-CARIMBO-TEXTO";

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
pub(crate) struct Moldura {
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
pub(crate) fn ajustar_texto(valor: &str, altura: f64, largura: f64) -> (String, f64) {
    ajustar_texto_ate(valor, altura, largura, altura * 0.55, true)
}

/// Altura mínima do valor de um atributo do bloco de arquitetura antes do corte, em mm (R3 da revisão do
/// PR 144): o texto encolhe até aqui, e só então, se os campos que podem ser cortados ainda não cabem, sai com `...`.
pub(crate) const ALTURA_MINIMA_DO_VALOR: f64 = 1.8;

/// Como [`ajustar_texto`], com a altura mínima `minima` e, se `cortar` é falso, sem corte: o valor sai inteiro
/// na altura mínima, mesmo que passe da célula.
fn ajustar_texto_ate(
    valor: &str,
    altura: f64,
    largura: f64,
    minima: f64,
    cortar: bool,
) -> (String, f64) {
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
    if w1 * minima <= largura {
        return (limpo, largura / w1);
    }
    if !cortar {
        return (limpo, minima);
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
    desenhar_em(projeto, prancha_id, prancha, do_desenho, hoje, false)
}

/// Como [`desenhar`], mas para o **DXF** (6D): o carimbo padrão vai como bloco
/// [`NOME_DO_BLOCO_PADRAO`] com ATTDEFs e uma inserção com os atributos preenchidos (o usuário
/// edita no AutoCAD com ATTEDIT), em vez de linhas e textos soltos. O carimbo de bloco da empresa
/// é o mesmo da tela (a inserção com atributos). Os valores que encolhem ou são cortados com `...`
/// saem **como no PDF**: o atributo grava o texto já ajustado.
pub(crate) fn desenhar_para_dxf(
    projeto: &Projeto,
    prancha_id: Id<Prancha>,
    prancha: &Prancha,
    do_desenho: &Documento2D,
    hoje: &str,
) -> Moldura {
    desenhar_em(projeto, prancha_id, prancha, do_desenho, hoje, true)
}

fn desenhar_em(
    projeto: &Projeto,
    prancha_id: Id<Prancha>,
    prancha: &Prancha,
    do_desenho: &Documento2D,
    hoje: &str,
    para_dxf: bool,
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
            } else if para_dxf {
                carimbo_padrao_em_bloco(&mut b, prancha, &valores, x0, y0, x1);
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
    // O valor que não cabe na célula (a largura é a até a divisão à direita) diminui ou sai com
    // `...`, como no carimbo padrão: o bloco do carimbo não tem como escapar da célula.
    // R3 (revisão do PR 144): só o bloco de arquitetura encolhe e corta os valores. O carimbo da empresa
    // sai como antes (valor inteiro, na altura dele), porque o desenho é dele e não se corta o que o
    // usuário pôs. No de arquitetura, FOLHA, ESCALA, REVISAO e DATA nunca são cortadas.
    let arquitetura = nome == NOME_DO_BLOCO_ARQUITETURA;
    let atributos = atributos_da_insercao(&bloco, posicao, 1.0, |def| {
        valor_do_campo(prancha, valores, &def.etiqueta).map(|v| {
            if !arquitetura {
                return (v, None);
            }
            let largura = largura_livre_do_atributo(&bloco, def);
            let cortar = !CAMPOS_QUE_NAO_SE_CORTAM.contains(&def.etiqueta.as_str());
            let (texto, altura) = ajustar_texto_ate(
                &v,
                def.texto.altura,
                largura,
                ALTURA_MINIMA_DO_VALOR,
                cortar,
            );
            (texto, Some(altura))
        })
    });
    let mut insercao = Insercao {
        nome_bloco: bloco.nome.clone(),
        posicao,
        ..Insercao::default()
    };
    let atributos_no_bloco = atributos.len();
    insercao.atributos = atributos;
    if atributos_no_bloco == 0 {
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

/// Os atributos (ATTRIB) da inserção de `bloco` em `posicao` com escala uniforme `escala` e
/// rotação 0: um por ATTDEF do bloco, na ordem dele, com a posição já nas coordenadas de quem
/// insere. `valor` dá, para cada definição, o valor do atributo e, se quiser, a altura do texto (em
/// mm de papel); `None` deixa o valor e a altura do bloco (a altura vale vezes `escala`).
fn atributos_da_insercao(
    bloco: &Bloco,
    posicao: Vetor3D,
    escala: f64,
    mut valor: impl FnMut(&DefinicaoAtributo) -> Option<(String, Option<f64>)>,
) -> Vec<modelo::Atributo> {
    let m = Matriz2D::da_insercao(
        bloco.ponto_base,
        posicao,
        Vetor3D::novo(escala, escala, 1.0),
        0.0,
    );
    let mut atributos = Vec::new();
    for e in &bloco.entidades {
        let Forma2D::DefinicaoAtributo(def) = &e.forma else {
            continue;
        };
        let mut texto = def.texto.clone();
        texto.altura *= escala;
        if let Some((v, altura)) = valor(def) {
            texto.valor = v;
            if let Some(a) = altura {
                texto.altura = a;
            }
        }
        // Os atributos ficam nas coordenadas de quem insere.
        let p = m.aplicar(modelo::Ponto2D::novo(texto.posicao.x, texto.posicao.y));
        texto.posicao = Vetor3D::novo(p.x, p.y, texto.posicao.z);
        let a = m.aplicar(modelo::Ponto2D::novo(
            texto.ponto_alinhamento.x,
            texto.ponto_alinhamento.y,
        ));
        texto.ponto_alinhamento = Vetor3D::novo(a.x, a.y, texto.ponto_alinhamento.z);
        atributos.push(modelo::Atributo {
            comuns: e.comuns.clone(),
            texto,
            etiqueta: def.etiqueta.clone(),
            opcoes: def.opcoes,
        });
    }
    atributos
}

/// O nome do bloco do carimbo padrão Axiordos no DXF.
pub const NOME_DO_BLOCO_PADRAO: &str = "AX-CARIMBO-PADRAO";

/// O carimbo padrão como **bloco com atributos** (o do DXF): a mesma geometria de
/// [`carimbo_padrao`] com o canto inferior esquerdo na origem e a largura cheia
/// ([`LARGURA_DO_CARIMBO`]): o quadro, as divisões e as legendas, e um ATTDEF por campo de
/// [`CAMPOS_DO_CARIMBO_PADRAO`] (a etiqueta é a do campo, a pergunta é a legenda), no lugar e com a
/// altura em que o PDF escreve o valor.
pub fn bloco_do_carimbo_padrao() -> Bloco {
    let mut bloco = Bloco::novo(NOME_DO_BLOCO_PADRAO);
    bloco.descricao = "Carimbo padrão Axiordos (campos como atributos)".to_owned();
    let mut n: u128 = 0;
    let mut nova = |forma: Forma2D, camada: &str| {
        n += 1;
        Entidade2D {
            id: Id::de_uuid(Uuid::from_u128(
                0xA712_0000_0000_0000_0000_0000_0000_0000 + n,
            )),
            comuns: Propriedades {
                camada: camada.to_owned(),
                cor: COR_POR_CAMADA,
                espessura: ESPESSURA_POR_CAMADA,
                ..Propriedades::default()
            },
            forma,
        }
    };
    let altura = altura_do_carimbo();
    let mut quadro = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for (x, y) in [
        (0.0, 0.0),
        (LARGURA_DO_CARIMBO, 0.0),
        (LARGURA_DO_CARIMBO, altura),
        (0.0, altura),
    ] {
        quadro.acrescentar(x, y, 0.0);
    }
    let e = nova(Forma2D::Polilinha(quadro), CAMADA_CARIMBO);
    bloco.entidades.push(e);
    let linha = |a: (f64, f64), b: (f64, f64)| {
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(a.0, a.1, 0.0),
            fim: Vetor3D::novo(b.0, b.1, 0.0),
        })
    };
    let mut topo = altura;
    for (h, altura_do_valor, celulas) in LINHAS {
        let base = topo - h;
        if base > 1e-9 {
            let e = nova(
                linha((0.0, base), (LARGURA_DO_CARIMBO, base)),
                CAMADA_CARIMBO,
            );
            bloco.entidades.push(e);
        }
        let mut x = 0.0;
        for (k, (etiqueta, w)) in celulas.iter().enumerate() {
            if k > 0 {
                let e = nova(linha((x, base), (x, topo)), CAMADA_CARIMBO);
                bloco.entidades.push(e);
            }
            if let Some(campo) = CAMPOS_DO_CARIMBO_PADRAO
                .iter()
                .find(|c| c.etiqueta == *etiqueta)
            {
                let p = Vetor3D::novo(x + 1.0, topo - 1.0 - ALTURA_DA_LEGENDA, 0.0);
                let legenda = Texto {
                    posicao: p,
                    ponto_alinhamento: p,
                    altura: ALTURA_DA_LEGENDA,
                    valor: campo.rotulo.to_owned(),
                    ..Texto::default()
                };
                let e = nova(Forma2D::Texto(legenda), CAMADA_CARIMBO_TEXTO);
                bloco.entidades.push(e);
                let p = Vetor3D::novo(x + 1.0, base + 2.0, 0.0);
                let definicao = DefinicaoAtributo {
                    texto: Texto {
                        posicao: p,
                        ponto_alinhamento: p,
                        altura: altura_do_valor,
                        valor: String::new(),
                        ..Texto::default()
                    },
                    etiqueta: campo.etiqueta.to_owned(),
                    opcoes: 0,
                    pergunta: campo.rotulo.to_owned(),
                };
                let e = nova(Forma2D::DefinicaoAtributo(definicao), CAMADA_CARIMBO_TEXTO);
                bloco.entidades.push(e);
            }
            x += w;
        }
        topo = base;
    }
    bloco
}

/// O carimbo padrão do DXF: o bloco [`NOME_DO_BLOCO_PADRAO`] (entra na tabela de blocos do
/// documento da moldura) e uma inserção com os atributos preenchidos, com o canto inferior direito
/// na área útil. Em área útil mais estreita que [`LARGURA_DO_CARIMBO`] a inserção usa escala
/// uniforme (`largura / 175`), o que reduz também a altura (o PDF só estreita as células).
fn carimbo_padrao_em_bloco(
    b: &mut Construtor,
    prancha: &Prancha,
    valores: &[(CampoAutomatico, String)],
    x0: f64,
    y0: f64,
    x1: f64,
) {
    let largura = LARGURA_DO_CARIMBO.min(x1 - x0);
    let fator = largura / LARGURA_DO_CARIMBO;
    // Sempre o bloco padrão do programa. Se o desenho já tem outro bloco com o nome reservado (um
    // projeto gravado quando o importador ainda o aceitava), o padrão entra com nome único e o do
    // desenho fica como está: "voltar ao padrão" tem de sair com o padrão também no DXF.
    let padrao = bloco_do_carimbo_padrao();
    let mut nome = NOME_DO_BLOCO_PADRAO.to_owned();
    let mut k = 1usize;
    let existe = loop {
        match b.doc.bloco(&nome) {
            None => break false,
            Some(x) if mesmo_conteudo(x, &padrao) => break true,
            Some(_) => {
                k += 1;
                nome = format!("{NOME_DO_BLOCO_PADRAO}_{k}");
            }
        }
    };
    let mut bloco = padrao;
    bloco.nome = nome;
    if !existe {
        b.doc.blocos.push(bloco.clone());
    }
    let posicao = Vetor3D::novo(x1 - largura, y0, 0.0);
    let atributos = atributos_da_insercao(&bloco, posicao, fator, |def| {
        let valor = valor_do_campo(prancha, valores, &def.etiqueta).unwrap_or_default();
        let celula = LINHAS
            .iter()
            .flat_map(|(_, alt, celulas)| celulas.iter().map(move |(e, w)| (*e, *w, *alt)))
            .find(|(e, _, _)| *e == def.etiqueta);
        let (_, w, altura_do_valor) = celula?;
        let (texto, altura) = ajustar_texto(&valor, altura_do_valor * fator, w * fator - 2.0);
        Some((texto, Some(altura)))
    });
    let insercao = Insercao {
        nome_bloco: bloco.nome,
        posicao,
        escala: Vetor3D::novo(fator, fator, 1.0),
        rotacao: 0.0,
        atributos,
    };
    b.empurrar(CAMADA_CARIMBO, Forma2D::Insercao(insercao));
}

/// O nome do bloco do carimbo de arquitetura embutido (o caderno o põe em cada prancha que gera).
pub const NOME_DO_BLOCO_ARQUITETURA: &str = "AX-CARIMBO-ARQ";

/// Largura do carimbo de arquitetura, em mm (a do carimbo da NBR 10068: cabe em A4 e nas maiores).
pub const LARGURA_DO_CARIMBO_ARQUITETURA: f64 = 175.0;

/// As linhas do carimbo de arquitetura, de cima para baixo: altura da linha, altura do valor e as
/// células `(etiqueta, legenda, largura)`. `None` na etiqueta é a célula do logotipo (sem atributo:
/// o retângulo fica reservado; no PDF, o logotipo do escritório vai dentro dele, ver
/// `caderno::carregar_logotipo`). As larguras de cada linha somam
/// [`LARGURA_DO_CARIMBO_ARQUITETURA`].
type LinhaDoCarimboArquitetura = (
    f64,
    f64,
    &'static [(Option<&'static str>, &'static str, f64)],
);

const LINHAS_ARQUITETURA: [LinhaDoCarimboArquitetura; 7] = [
    (
        16.0,
        5.0,
        &[
            (None, "Logotipo", 40.0),
            (Some("PROJETO"), "Projeto", 135.0),
        ],
    ),
    (
        14.0,
        5.0,
        &[
            (Some("TITULO"), "Título da prancha", 110.0),
            (Some("ESCRITORIO"), "Escritório", 65.0),
        ],
    ),
    (
        12.0,
        3.5,
        &[
            (Some("CLIENTE"), "Cliente", 70.0),
            (Some("ARQUITETO"), "Arquiteto responsável", 70.0),
            (Some("REGISTRO"), "Registro profissional", 35.0),
        ],
    ),
    (12.0, 3.5, &[(Some("ENDERECO"), "Endereço da obra", 175.0)]),
    (
        12.0,
        3.5,
        &[
            (Some("FASE"), "Fase", 50.0),
            (Some("CONTATO"), "Contato", 125.0),
        ],
    ),
    (
        12.0,
        3.5,
        &[
            (Some("AREA_TERRENO"), "Área do terreno", 60.0),
            (Some("AREA_CONSTRUIDA"), "Área construída", 60.0),
            (Some("REVISAO"), "Revisão", 55.0),
        ],
    ),
    (
        12.0,
        3.5,
        &[
            (Some("DATA"), "Data", 30.0),
            (Some("ESCALA"), "Escala", 30.0),
            (Some("FOLHA"), "Folha", 30.0),
            // R2: o selo CONFERIR das pranchas com pendência vai aqui (ou na FASE, na fase padrão).
            (Some("OBSERVACOES"), "Observações", 85.0),
        ],
    ),
];

/// A altura total do carimbo de arquitetura, em mm (90 no máximo: R10 da revisão do PR 144).
pub fn altura_do_carimbo_arquitetura() -> f64 {
    LINHAS_ARQUITETURA.iter().map(|l| l.0).sum()
}

/// A célula do logotipo no carimbo de arquitetura, em mm do bloco (`x0, y0, x1, y1`; o bloco tem o
/// canto inferior esquerdo na origem): a primeira célula da primeira linha, com 2 mm de margem em
/// volta. É a mesma caixa que o desenho do bloco reserva (o retângulo vazio).
pub fn retangulo_do_logotipo_arquitetura() -> [f64; 4] {
    let altura = altura_do_carimbo_arquitetura();
    let (h, _, celulas) = LINHAS_ARQUITETURA[0];
    let (_, _, w) = celulas[0];
    let base = altura - h;
    [2.0, base + 2.0, w - 2.0, altura - 5.0]
}

/// O carimbo de arquitetura como bloco com atributos: o quadro de [`LARGURA_DO_CARIMBO_ARQUITETURA`]
/// mm de largura com o canto inferior esquerdo na origem, as divisões (todas em `Linha`, para o
/// ajuste de texto achar a largura de cada célula) e um ATTDEF por campo. Os campos automáticos
/// (`PROJETO`, `TITULO`, `CLIENTE`, `ENDERECO`, `DATA`, `ESCALA`, `FOLHA`, `REVISAO`) saem do projeto;
/// os do escritório e as áreas (`ESCRITORIO`, `ARQUITETO`, `REGISTRO`, `CONTATO`, `FASE`,
/// `AREA_TERRENO`, `AREA_CONSTRUIDA`) são copiados para `Carimbo::campos` pelo caderno.
pub fn bloco_do_carimbo_arquitetura() -> Bloco {
    let mut bloco = Bloco::novo(NOME_DO_BLOCO_ARQUITETURA);
    bloco.descricao = "Carimbo de arquitetura padrão (caderno)".to_owned();
    let mut n: u128 = 0;
    let mut nova = |forma: Forma2D, camada: &str| {
        n += 1;
        Entidade2D {
            id: Id::de_uuid(Uuid::from_u128(
                0xA714_0000_0000_0000_0000_0000_0000_0000 + n,
            )),
            comuns: Propriedades {
                camada: camada.to_owned(),
                cor: COR_POR_CAMADA,
                espessura: ESPESSURA_POR_CAMADA,
                ..Propriedades::default()
            },
            forma,
        }
    };
    let altura = altura_do_carimbo_arquitetura();
    let linha = |a: (f64, f64), b: (f64, f64)| {
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(a.0, a.1, 0.0),
            fim: Vetor3D::novo(b.0, b.1, 0.0),
        })
    };
    let l = LARGURA_DO_CARIMBO_ARQUITETURA;
    // O quadro externo, em quatro linhas.
    for (a, b) in [
        ((0.0, 0.0), (l, 0.0)),
        ((l, 0.0), (l, altura)),
        ((l, altura), (0.0, altura)),
        ((0.0, altura), (0.0, 0.0)),
    ] {
        let e = nova(linha(a, b), CAMADA_CARIMBO);
        bloco.entidades.push(e);
    }
    let mut topo = altura;
    for (h, altura_do_valor, celulas) in LINHAS_ARQUITETURA {
        let base = topo - h;
        if base > 1e-9 {
            let e = nova(linha((0.0, base), (l, base)), CAMADA_CARIMBO);
            bloco.entidades.push(e);
        }
        let mut x = 0.0;
        for (k, (etiqueta, legenda, w)) in celulas.iter().enumerate() {
            if k > 0 {
                let e = nova(linha((x, base), (x, topo)), CAMADA_CARIMBO);
                bloco.entidades.push(e);
            }
            let p = Vetor3D::novo(x + 1.0, topo - 1.0 - ALTURA_DA_LEGENDA, 0.0);
            let texto_legenda = Texto {
                posicao: p,
                ponto_alinhamento: p,
                altura: ALTURA_DA_LEGENDA,
                valor: (*legenda).to_owned(),
                ..Texto::default()
            };
            let e = nova(Forma2D::Texto(texto_legenda), CAMADA_CARIMBO_TEXTO);
            bloco.entidades.push(e);
            match etiqueta {
                Some(etiqueta) => {
                    let p = Vetor3D::novo(x + 1.0, base + 2.0, 0.0);
                    let definicao = DefinicaoAtributo {
                        texto: Texto {
                            posicao: p,
                            ponto_alinhamento: p,
                            altura: altura_do_valor,
                            valor: String::new(),
                            ..Texto::default()
                        },
                        etiqueta: (*etiqueta).to_owned(),
                        opcoes: 0,
                        pergunta: (*legenda).to_owned(),
                    };
                    let e = nova(Forma2D::DefinicaoAtributo(definicao), CAMADA_CARIMBO_TEXTO);
                    bloco.entidades.push(e);
                }
                None => {
                    // O logotipo: um retângulo reservado dentro da célula, sem nada dentro.
                    let (x0, y0, x1, y1) = (x + 2.0, base + 2.0, x + w - 2.0, topo - 5.0);
                    for (a, b) in [
                        ((x0, y0), (x1, y0)),
                        ((x1, y0), (x1, y1)),
                        ((x1, y1), (x0, y1)),
                        ((x0, y1), (x0, y0)),
                    ] {
                        let e = nova(linha(a, b), CAMADA_CARIMBO);
                        bloco.entidades.push(e);
                    }
                }
            }
            x += w;
        }
        topo = base;
    }
    bloco
}

/// Os campos do bloco de arquitetura que nunca são cortados com `...` (encolhem até 1,8 mm e ficam inteiros).
const CAMPOS_QUE_NAO_SE_CORTAM: [&str; 4] = ["FOLHA", "ESCALA", "REVISAO", "DATA"];

/// A largura, em mm, de que o valor do atributo dispõe na célula: a faixa entre as divisões (linhas
/// verticais) que ficam à esquerda e à direita do ponto de alinhamento do texto, menos 2 mm de folga. O
/// alinhamento horizontal conta: à esquerda, o texto vai até a divisão da direita; à direita, até a da
/// esquerda; ao centro, até a mais próxima das duas. Sem divisão, a largura é infinita (o valor não é
/// apertado). Só conta a linha que cobre a altura do texto. Texto girado não entra no ajuste (infinito).
fn largura_livre_do_atributo(bloco: &Bloco, def: &DefinicaoAtributo) -> f64 {
    if def.texto.rotacao.abs() > 1e-9 {
        return f64::INFINITY;
    }
    let x = def.texto.posicao.x;
    let y0 = def.texto.posicao.y;
    let y1 = y0 + def.texto.altura;
    let mut esquerda = f64::NEG_INFINITY;
    let mut direita = f64::INFINITY;
    for e in &bloco.entidades {
        let Forma2D::Linha(l) = &e.forma else {
            continue;
        };
        if (l.inicio.x - l.fim.x).abs() > 1e-9 {
            continue;
        }
        let (ya, yb) = (l.inicio.y.min(l.fim.y), l.inicio.y.max(l.fim.y));
        if ya > y0 + 1e-6 || yb < y1 - 1e-6 {
            continue;
        }
        if l.inicio.x > x + 1e-6 {
            direita = direita.min(l.inicio.x);
        } else if l.inicio.x < x - 1e-6 {
            esquerda = esquerda.max(l.inicio.x);
        }
    }
    match def.texto.alinhamento_h {
        // Direita: o texto termina em x.
        2 => x - esquerda - 2.0,
        // Centro: o texto cresce para os dois lados de x.
        1 => 2.0 * (x - esquerda).min(direita - x) - 2.0,
        // Esquerda (e os demais alinhamentos, tratados como à esquerda): o texto começa em x.
        _ => direita - x - 2.0,
    }
}

#[cfg(test)]
mod testes_do_carimbo_de_arquitetura {
    use super::*;

    /// A célula do ESCRITORIO começa em x = 110 (a do TITULO tem 110 mm); o texto entra em x = 111 e a
    /// divisão da direita é a borda do quadro, em 175. Sobram 175 - 111 - 2 = 62 mm.
    #[test]
    fn largura_livre_vai_ate_a_divisao_da_direita() {
        let bloco = bloco_do_carimbo_arquitetura();
        let def = bloco
            .entidades
            .iter()
            .find_map(|e| match &e.forma {
                Forma2D::DefinicaoAtributo(d) if d.etiqueta == "ESCRITORIO" => Some(d.clone()),
                _ => None,
            })
            .expect("ATTDEF ESCRITORIO");
        let largura = largura_livre_do_atributo(&bloco, &def);
        assert!((largura - 62.0).abs() < 1e-6, "largura livre {largura}");
    }

    /// A célula da FASE (x = 0 a 50, na linha de baixo do bloco) tem a divisão em 50 mm à direita: a
    /// largura livre é 50 - 1 - 2 = 47 mm. As divisões seguintes (80, 110, 140) e a borda não contam,
    /// porque a de 50 é a primeira.
    #[test]
    fn largura_livre_para_na_divisoria_da_propria_linha() {
        let bloco = bloco_do_carimbo_arquitetura();
        let def = bloco
            .entidades
            .iter()
            .find_map(|e| match &e.forma {
                Forma2D::DefinicaoAtributo(d) if d.etiqueta == "FASE" => Some(d.clone()),
                _ => None,
            })
            .expect("ATTDEF FASE");
        let largura = largura_livre_do_atributo(&bloco, &def);
        assert!((largura - 47.0).abs() < 1e-6, "largura livre {largura}");
    }
}
