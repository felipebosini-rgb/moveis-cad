//! O percurso do documento: de cada entidade as primitivas, com camada, cor, espessura e tipo de
//! linha resolvidos, a matriz das inserções e as janelas do papel.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use modelo::{
    Atributo, Bloco, COR_POR_BLOCO, COR_POR_CAMADA, Camada, Chamada, ESPESSURA_POR_BLOCO,
    ESPESSURA_POR_CAMADA, Entidade2D, Forma2D, Hachura, Janela, Polilinha, Ponto2D, Propriedades,
    Solido, Texto, TextoMultilinha, TipoLinha, mesmo_nome,
};

use super::cores::CorExibicao;
use super::geometria::{
    MAXIMO_DE_LADOS, Matriz2D, OrcamentoDeLados, lados_do_arco, lados_minimos, mm_por_unidade,
    normalizar,
};
use super::hachura as hach;
use super::janelas::{
    contorno_com_poligono, contorno_da_janela, matriz_da_janela, matriz_da_janela_com_escala,
    poligono_do_contorno_limitado,
};
use super::mtexto::{
    TextoDesenhado, TrechoLocal, TrechoSimples, trecho_do_texto_simples, trechos_do_mtext,
};
use super::tracejado::{Padrao, Peca, Tracejador, Trecho, recortar, varredura};
use super::{
    CARACTERES_POR_TRECHO, ConteudoDaVista, ESPESSURA_DE_LINHA_PADRAO, Exibicao, FormaPrimitiva,
    NIVEL_MAXIMO, OpcoesExibicao, Primitiva, Recorte, VistasDasJanelas, aviso_de_teto,
    aviso_de_teto_de_caracteres, aviso_de_teto_de_pontos, aviso_de_trabalho_da_montagem,
};
use crate::cotas::PADRAO_DIMASZ;
use crate::documento::{Documento2D, Folha};
use crate::fonte::resolver_fonte_do_estilo;
use crate::setas::nome_da_seta;

/// Visitas de entidade por primitiva do teto: o limite de trabalho contra blocos que inserem
/// blocos vazios (nada vira primitiva, mas o percurso cresce com a potência do aninhamento).
const VISITAS_POR_PRIMITIVA: usize = 4;

/// O que muda de uma inserção para o que ela contém.
#[derive(Clone)]
struct Ctx<'d> {
    m: Matriz2D,
    camada_pai: Option<Arc<str>>,
    cor_pai: CorExibicao,
    espessura_pai: i32,
    tipo_pai: Option<&'d TipoLinha>,
    nivel: usize,
}

impl Ctx<'_> {
    fn raiz() -> Self {
        Ctx {
            m: Matriz2D::IDENTIDADE,
            camada_pai: None,
            cor_pai: CorExibicao::de_aci(7),
            espessura_pai: ESPESSURA_DE_LINHA_PADRAO,
            tipo_pai: None,
            nivel: 0,
        }
    }
}

/// Camada, cor e espessura de uma primitiva.
#[derive(Clone)]
struct Base {
    camada: Arc<str>,
    cor: CorExibicao,
    espessura: i32,
}

struct Resolvido<'d> {
    base: Base,
    camada: Option<&'d Camada>,
    tipo: Option<&'d TipoLinha>,
}

/// O recorte em vigor (o modelo desenhado dentro de uma janela do papel).
#[derive(Clone)]
struct RecorteAtual {
    min: Ponto2D,
    max: Ponto2D,
    poligono: Option<Arc<Vec<Ponto2D>>>,
}

struct Montador<'d, 'x> {
    doc: &'d Documento2D,
    opcoes: &'d OpcoesExibicao,
    x: &'x mut Exibicao,
    /// Tolerância das curvas, na unidade do desenho.
    tol: f64,
    blocos: HashMap<String, Option<&'d Bloco>>,
    camadas: HashMap<String, Option<&'d Camada>>,
    tipos: HashMap<String, Option<&'d TipoLinha>>,
    nomes: HashMap<String, Arc<str>>,
    estilos_vistos: HashSet<String>,
    abertos: Vec<&'d Bloco>,
    recorte: Option<RecorteAtual>,
    /// Camadas congeladas só na janela cujo modelo está sendo desenhado.
    congeladas_da_janela: Option<Vec<String>>,
    lista_folha: Option<&'d [Entidade2D]>,
    /// O que cada janela de vista mostra (só na montagem de uma prancha; ver
    /// [`Exibicao::montar_folha_com_vistas`]). `None`: a janela com vista mostra só a borda.
    vistas: Option<&'d VistasDasJanelas<'d>>,
    origem: Option<modelo::Id<Entidade2D>>,
    profundidade: usize,
    visitas: usize,
    /// Bytes de texto já lidos (medidos pela fonte), contra `teto_de_caracteres`: o tempo de um
    /// texto cresce com o tamanho dele, e um bloco com texto grande pode ser inserido muitas
    /// vezes.
    texto_lido: usize,
    /// Trabalho já gasto no cálculo das hachuras (ver [`super::TETO_DE_TRABALHO_DA_MONTAGEM`]).
    trabalho_de_hachura: usize,
    /// As hachuras já calculadas nesta montagem: a mesma hachura (o mesmo objeto do documento) na
    /// mesma tolerância e no mesmo limite de pontos só é calculada uma vez, por maior que seja
    /// o número de inserções dela. Chave: endereço da hachura, tolerância local e limite de
    /// pontos.
    hachuras_calculadas: HashMap<(usize, u64, usize), Arc<hach::HachuraCalculada>>,
    /// Se os números de cada hachura e polilinha grande já conferidos são finitos.
    finitas_das_grandes: HashMap<usize, bool>,
    /// Peso (pontos) do que `hachuras_calculadas` guarda, contra [`PESO_DO_CACHE_DE_HACHURAS`].
    peso_das_hachuras: usize,
    cheio: bool,
}

/// Máximo de pontos guardados no cache de hachuras de uma montagem (16 MB): passando disso a
/// hachura é calculada de novo a cada inserção, como antes do cache.
const PESO_DO_CACHE_DE_HACHURAS: usize = 1_000_000;

pub(super) fn montar_modelo(doc: &Documento2D, opcoes: &OpcoesExibicao) -> Exibicao {
    let mut x = Exibicao::nova();
    {
        let mut m = Montador::novo(doc, opcoes, &mut x);
        m.lista(&doc.modelo, &Ctx::raiz());
    }
    x
}

pub(super) fn montar_folha(doc: &Documento2D, folha: &Folha, opcoes: &OpcoesExibicao) -> Exibicao {
    let mut x = Exibicao::nova();
    {
        let mut m = Montador::novo(doc, opcoes, &mut x);
        // A folha vive tanto quanto o documento para quem chama; o percurso não guarda a
        // referência depois de voltar.
        let entidades: &[Entidade2D] = &folha.entidades;
        m.lista_folha = Some(entidades);
        m.lista(entidades, &Ctx::raiz());
    }
    x
}

pub(super) fn montar_folha_com_vistas<'d>(
    doc: &'d Documento2D,
    folha: &'d Folha,
    vistas: &'d VistasDasJanelas<'d>,
    opcoes: &'d OpcoesExibicao,
) -> Exibicao {
    let mut x = Exibicao::nova();
    {
        let mut m = Montador::novo(doc, opcoes, &mut x);
        let entidades: &'d [Entidade2D] = &folha.entidades;
        m.lista_folha = Some(entidades);
        m.vistas = Some(vistas);
        m.lista(entidades, &Ctx::raiz());
    }
    x
}

pub(super) fn acrescentar(
    x: &mut Exibicao,
    doc: &Documento2D,
    e: &Entidade2D,
    opcoes: &OpcoesExibicao,
) {
    let mut m = Montador::novo(doc, opcoes, x);
    m.entidade(e, &Ctx::raiz());
}

fn eh_de_cima(e: &Propriedades) -> bool {
    e.extrusao.x.abs() <= 1e-9 && e.extrusao.y.abs() <= 1e-9 && e.extrusao.z > 0.0
}

fn texto_finito(t: &Texto) -> bool {
    [
        t.posicao.x,
        t.posicao.y,
        t.posicao.z,
        t.ponto_alinhamento.x,
        t.ponto_alinhamento.y,
        t.altura,
        t.rotacao,
        t.fator_largura,
        t.inclinacao,
    ]
    .iter()
    .all(|v| v.is_finite())
}

fn finito2(p: Ponto2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn forma_finita(f: &FormaPrimitiva) -> bool {
    match f {
        FormaPrimitiva::Segmento { a, b } => finito2(*a) && finito2(*b),
        FormaPrimitiva::Arco {
            centro,
            raio,
            angulo_inicio,
            angulo_fim,
            ..
        } => {
            finito2(*centro)
                && raio.is_finite()
                && angulo_inicio.is_finite()
                && angulo_fim.is_finite()
        }
        FormaPrimitiva::Poligono { pontos, .. } => pontos.iter().all(|p| finito2(*p)),
        FormaPrimitiva::Texto(t) => {
            finito2(t.base)
                && t.altura.is_finite()
                && t.largura.is_finite()
                && t.rotacao.is_finite()
        }
    }
}

impl<'d, 'x> Montador<'d, 'x> {
    fn novo(doc: &'d Documento2D, opcoes: &'d OpcoesExibicao, x: &'x mut Exibicao) -> Self {
        let mm = mm_por_unidade(doc.unidade);
        let tol = if mm > 0.0 {
            opcoes.tolerancia_mm / mm
        } else {
            opcoes.tolerancia_mm
        };
        Montador {
            doc,
            opcoes,
            x,
            tol,
            blocos: HashMap::new(),
            camadas: HashMap::new(),
            tipos: HashMap::new(),
            nomes: HashMap::new(),
            estilos_vistos: HashSet::new(),
            abertos: Vec::new(),
            recorte: None,
            congeladas_da_janela: None,
            lista_folha: None,
            vistas: None,
            origem: None,
            profundidade: 0,
            visitas: 0,
            texto_lido: 0,
            trabalho_de_hachura: 0,
            hachuras_calculadas: HashMap::new(),
            finitas_das_grandes: HashMap::new(),
            peso_das_hachuras: 0,
            cheio: false,
        }
    }

    fn avisar(&mut self, t: &str) {
        self.x.avisar(t.to_owned());
    }

    // -----------------------------------------------------------------------------------
    // Buscas com cache
    // -----------------------------------------------------------------------------------

    fn achar_bloco(&mut self, nome: &str) -> Option<&'d Bloco> {
        if let Some(b) = self.blocos.get(nome) {
            return *b;
        }
        let b = self.doc.bloco(nome);
        self.blocos.insert(nome.to_owned(), b);
        b
    }

    fn achar_camada(&mut self, nome: &str) -> Option<&'d Camada> {
        if let Some(c) = self.camadas.get(nome) {
            return *c;
        }
        let c = self.doc.camada(nome);
        self.camadas.insert(nome.to_owned(), c);
        c
    }

    fn achar_tipo(&mut self, nome: &str) -> Option<&'d TipoLinha> {
        if let Some(t) = self.tipos.get(nome) {
            return *t;
        }
        let t = self.doc.tipo_linha(nome);
        self.tipos.insert(nome.to_owned(), t);
        t
    }

    fn nome_compartilhado(&mut self, nome: &str) -> Arc<str> {
        if let Some(n) = self.nomes.get(nome) {
            return n.clone();
        }
        let n: Arc<str> = Arc::from(nome);
        self.nomes.insert(nome.to_owned(), n.clone());
        n
    }

    // -----------------------------------------------------------------------------------
    // Saída
    // -----------------------------------------------------------------------------------

    fn por(&mut self, base: &Base, forma: FormaPrimitiva) {
        if self.cheio {
            return;
        }
        if self.x.primitivas.len() >= self.opcoes.teto_de_primitivas {
            self.cheio = true;
            self.x.avisar(aviso_de_teto(self.opcoes.teto_de_primitivas));
            return;
        }
        if !forma_finita(&forma) {
            self.avisar("Primitiva com número não finito não desenhada.");
            return;
        }
        match &forma {
            FormaPrimitiva::Poligono { pontos, .. } => {
                if self.x.pontos.saturating_add(pontos.len()) > self.opcoes.teto_de_pontos {
                    self.x
                        .avisar(aviso_de_teto_de_pontos(self.opcoes.teto_de_pontos));
                    return;
                }
                self.x.pontos += pontos.len();
            }
            FormaPrimitiva::Texto(t) => {
                let n = t.texto.chars().count();
                if self.x.caracteres.saturating_add(n) > self.opcoes.teto_de_caracteres {
                    self.x
                        .avisar(aviso_de_teto_de_caracteres(self.opcoes.teto_de_caracteres));
                    return;
                }
                self.x.caracteres += n;
            }
            _ => {}
        }
        let (origem, recorte) = match &self.recorte {
            None => (self.origem, None),
            Some(r) => (
                None,
                Some(Recorte {
                    min: r.min,
                    max: r.max,
                    poligono: r.poligono.clone(),
                }),
            ),
        };
        self.x.primitivas.push(Primitiva {
            camada: base.camada.clone(),
            cor: base.cor,
            espessura: base.espessura,
            origem,
            recorte,
            forma,
        });
    }

    fn segmento(&mut self, base: &Base, a: Ponto2D, b: Ponto2D) {
        self.por(base, FormaPrimitiva::Segmento { a, b });
    }

    fn poligono(&mut self, base: &Base, pontos: Vec<Ponto2D>, inicio_aneis: Vec<usize>) {
        self.por(
            base,
            FormaPrimitiva::Poligono {
                pontos,
                inicio_aneis,
            },
        );
    }

    fn emitir_peca(&mut self, base: &Base, p: &Peca) {
        match *p {
            Peca::Reta { a, b } => self.segmento(base, a, b),
            Peca::Arco {
                centro,
                raio,
                inicio,
                fim,
                circulo,
                ..
            } => self.por(
                base,
                FormaPrimitiva::Arco {
                    centro,
                    raio,
                    angulo_inicio: if circulo { 0.0 } else { inicio },
                    angulo_fim: if circulo { 360.0 } else { fim },
                    circulo,
                },
            ),
        }
    }

    /// Emite o caminho (já em coordenadas finais) com o tipo de linha: contínuo, ou em traços.
    fn emitir_caminho(
        &mut self,
        base: &Base,
        pecas: &[Peca],
        tipo: Option<&TipoLinha>,
        escala_tipo: f64,
    ) {
        let escala_entidade = if escala_tipo > 0.0 && escala_tipo.is_finite() {
            escala_tipo
        } else {
            1.0
        };
        let ltscale = self.doc.escala_tipos_linha;
        let ltscale = if ltscale > 0.0 && ltscale.is_finite() {
            ltscale
        } else {
            1.0
        };
        let padrao = tipo.and_then(|t| Padrao::novo(&t.elementos, ltscale * escala_entidade));
        let Some(padrao) = padrao else {
            for p in pecas {
                self.emitir_peca(base, p);
            }
            return;
        };
        let teto = self.opcoes.teto_de_tracos;
        let mut tracejador = Tracejador::novo(&padrao);
        let mut saida: Vec<Peca> = Vec::new();
        let mut trechos: Vec<Trecho> = Vec::new();
        for p in pecas {
            trechos.clear();
            let len = p.comprimento();
            if !len.is_finite() {
                continue;
            }
            if tracejador.andar(len, teto, &mut trechos).is_err()
                || saida.len() + trechos.len() > teto
            {
                self.avisar("Tipo de linha com traços demais para a entidade: desenhada contínua.");
                for p in pecas {
                    self.emitir_peca(base, p);
                }
                return;
            }
            for t in &trechos {
                saida.push(recortar(p, *t));
            }
        }
        for p in &saida {
            self.emitir_peca(base, p);
        }
    }

    // -----------------------------------------------------------------------------------
    // Resolução de camada, cor, espessura e tipo de linha
    // -----------------------------------------------------------------------------------

    /// `None` se a entidade não é desenhada (invisível, extrusão, camada congelada ou desligada).
    /// `atravessa_desligada`: inserção, cota e janela desenham mesmo com a camada desligada (o que
    /// está dentro e herda a camada some).
    fn resolver(
        &mut self,
        ctx: &Ctx<'d>,
        c: &Propriedades,
        atravessa_desligada: bool,
        ponto: bool,
    ) -> Option<Resolvido<'d>> {
        if c.invisivel {
            return None;
        }
        if !eh_de_cima(c) {
            self.avisar("Entidade com extrusão diferente de (0,0,1) não desenhada.");
            return None;
        }
        // Entidade de bloco na camada 0 fica na camada de quem insere.
        let nome: &str = match &ctx.camada_pai {
            Some(pai) if c.camada == "0" => pai,
            _ => &c.camada,
        };
        let cam = self.achar_camada(nome);
        // Congelada: nada. Desligada: some o que está nela; numa inserção ou cota, o que está na
        // camada 0 do bloco some (herda a camada), o que está em outra camada continua.
        if cam.is_some_and(|k| k.congelada) {
            return None;
        }
        if self
            .congeladas_da_janela
            .as_ref()
            .is_some_and(|l| l.iter().any(|n| mesmo_nome(n, nome)))
        {
            return None;
        }
        if cam.is_some_and(|k| !k.ligada) && !atravessa_desligada {
            return None;
        }
        if ponto && mesmo_nome(nome, "Defpoints") {
            return None;
        }
        let cor = match c.cor {
            COR_POR_CAMADA => match cam {
                None => CorExibicao::de_aci(7),
                Some(k) => match k.cor_rgb {
                    Some(rgb) => CorExibicao::de_rgb(rgb),
                    None => CorExibicao::de_aci(k.cor.abs().clamp(1, 255)),
                },
            },
            COR_POR_BLOCO => ctx.cor_pai,
            outra => match c.cor_rgb {
                Some(rgb) => CorExibicao::de_rgb(rgb),
                None => CorExibicao::de_aci(outra.abs().clamp(1, 255)),
            },
        };
        let da_camada = |k: Option<&Camada>| -> i32 {
            match k.map(|k| k.espessura) {
                Some(e) if e >= 0 => e,
                _ => ESPESSURA_DE_LINHA_PADRAO,
            }
        };
        let espessura = match c.espessura {
            ESPESSURA_POR_CAMADA => da_camada(cam),
            ESPESSURA_POR_BLOCO => ctx.espessura_pai,
            e if e >= 0 => e,
            _ => ESPESSURA_DE_LINHA_PADRAO,
        };
        // Tipo de linha: o da entidade; vazio ou "ByLayer", o da camada; "ByBlock", o de quem insere.
        let pedido = c.tipo_linha.trim();
        let tipo = if pedido.eq_ignore_ascii_case("ByBlock") {
            ctx.tipo_pai
        } else if pedido.is_empty() || pedido.eq_ignore_ascii_case("ByLayer") {
            match cam.map(|k| k.tipo_linha.as_str()) {
                Some(t) if t.eq_ignore_ascii_case("ByBlock") => ctx.tipo_pai,
                Some(t) if !t.is_empty() => self.achar_tipo(t),
                _ => None,
            }
        } else {
            self.achar_tipo(pedido)
        };
        let camada = self.nome_compartilhado(nome);
        Some(Resolvido {
            base: Base {
                camada,
                cor,
                espessura,
            },
            camada: cam,
            tipo,
        })
    }

    // -----------------------------------------------------------------------------------
    // Percurso
    // -----------------------------------------------------------------------------------

    fn lista(&mut self, entidades: &'d [Entidade2D], ctx: &Ctx<'d>) {
        for e in entidades {
            if self.cheio {
                return;
            }
            self.entidade(e, ctx);
        }
    }

    fn bloco(&mut self, b: &'d Bloco, ctx: &Ctx<'d>) {
        if ctx.nivel >= NIVEL_MAXIMO {
            self.avisar("Blocos aninhados com mais de 16 níveis não desenhados.");
            return;
        }
        if self.abertos.iter().any(|a| std::ptr::eq(*a, b)) {
            let aviso = format!("Bloco que insere a si mesmo não desenhado ({}).", b.nome);
            self.x.avisar(aviso);
            return;
        }
        self.abertos.push(b);
        let filho = Ctx {
            nivel: ctx.nivel + 1,
            ..ctx.clone()
        };
        self.lista(&b.entidades, &filho);
        self.abertos.pop();
    }

    /// Entrada de toda entidade: a de topo (profundidade 0) vira a origem das primitivas.
    fn entidade(&mut self, e: &Entidade2D, ctx: &Ctx<'d>) {
        if self.cheio {
            return;
        }
        self.visitas += 1;
        if self.visitas
            > self
                .opcoes
                .teto_de_primitivas
                .saturating_mul(VISITAS_POR_PRIMITIVA)
        {
            if !self.cheio {
                self.cheio = true;
                self.avisar("Exibição cortada: blocos que inserem blocos demais.");
            }
            return;
        }
        let antes = self.origem;
        if self.profundidade == 0 {
            self.origem = Some(e.id);
        }
        self.profundidade += 1;
        self.desenhar(e, ctx);
        self.profundidade -= 1;
        self.origem = antes;
    }

    /// Os números da entidade são finitos? A conta lê a entidade toda, e uma hachura ou
    /// polilinha grande inserida muitas vezes a refaria a cada inserção: o resultado dessas fica
    /// guardado por montagem (a chave é o endereço da entidade no documento).
    fn numeros_finitos(&mut self, e: &Entidade2D) -> bool {
        let grande = match &e.forma {
            Forma2D::Hachura(_) => true,
            Forma2D::Polilinha(p) => p.vertices.len() > 64,
            _ => false,
        };
        if !grande {
            return e.numeros_finitos();
        }
        let chave = e as *const Entidade2D as usize;
        if let Some(f) = self.finitas_das_grandes.get(&chave) {
            return *f;
        }
        let f = e.numeros_finitos();
        self.finitas_das_grandes.insert(chave, f);
        f
    }

    fn aviso_de_fonte(&mut self, estilo: &str) {
        if !self.estilos_vistos.insert(estilo.to_owned()) {
            return;
        }
        if let Some(es) = self.doc.estilo_texto(estilo) {
            let r = resolver_fonte_do_estilo(es);
            if let Some(a) = r.aviso {
                self.x.avisar(format!("Estilo de texto {}: {a}", es.nome));
            }
        }
    }

    fn desenhar(&mut self, e: &Entidade2D, ctx: &Ctx<'d>) {
        if matches!(e.forma, Forma2D::DefinicaoAtributo(_)) {
            return;
        }
        if !self.numeros_finitos(e) {
            self.avisar("Entidade com número não finito não desenhada.");
            return;
        }
        let atravessa = matches!(
            e.forma,
            Forma2D::Insercao(_) | Forma2D::Cota(_) | Forma2D::Janela(_)
        );
        let ponto = matches!(e.forma, Forma2D::Ponto(_));
        let Some(r) = self.resolver(ctx, &e.comuns, atravessa, ponto) else {
            return;
        };
        let base = r.base.clone();
        let m = ctx.m;
        let esc = e.comuns.escala_tipo;
        match &e.forma {
            Forma2D::Cota(c) => {
                if let Some(b) = self.achar_bloco(&c.nome_bloco) {
                    // O bloco *D já está nas coordenadas do desenho.
                    let filho = Ctx {
                        camada_pai: Some(base.camada.clone()),
                        cor_pai: base.cor,
                        espessura_pai: base.espessura,
                        tipo_pai: r.tipo,
                        ..ctx.clone()
                    };
                    self.bloco(b, &filho);
                }
            }
            Forma2D::Insercao(ins) => {
                if let Some(b) = self.achar_bloco(&ins.nome_bloco) {
                    let mi =
                        Matriz2D::da_insercao(b.ponto_base, ins.posicao, ins.escala, ins.rotacao);
                    let mf = m.compor(&mi);
                    if mf.finita() {
                        let filho = Ctx {
                            m: mf,
                            camada_pai: Some(base.camada.clone()),
                            cor_pai: base.cor,
                            espessura_pai: base.espessura,
                            tipo_pai: r.tipo,
                            nivel: ctx.nivel,
                        };
                        self.bloco(b, &filho);
                    } else {
                        self.avisar("Inserção com matriz não finita não desenhada.");
                    }
                }
                // Atributos já estão nas coordenadas de quem insere; "por bloco" é a cor da
                // inserção.
                let atributos_ctx = Ctx {
                    cor_pai: base.cor,
                    espessura_pai: base.espessura,
                    tipo_pai: r.tipo,
                    ..ctx.clone()
                };
                for a in &ins.atributos {
                    if a.opcoes & 1 == 0 {
                        self.atributo(a, &atributos_ctx);
                    }
                }
            }
            Forma2D::Linha(l) => {
                let a = m.aplicar(Ponto2D::novo(l.inicio.x, l.inicio.y));
                let b = m.aplicar(Ponto2D::novo(l.fim.x, l.fim.y));
                self.emitir_caminho(&base, &[Peca::Reta { a, b }], r.tipo, esc);
            }
            Forma2D::Arco(a) => {
                let mut pecas = Vec::new();
                let mut orc = OrcamentoDeLados::novo(MAXIMO_DE_LADOS, 1);
                self.pecas_do_arco(
                    &m,
                    Ponto2D::novo(a.centro.x, a.centro.y),
                    a.raio,
                    a.angulo_inicio,
                    a.angulo_fim,
                    false,
                    false,
                    &mut pecas,
                    &mut orc,
                );
                self.emitir_caminho(&base, &pecas, r.tipo, esc);
            }
            Forma2D::Circulo(c) => {
                let mut pecas = Vec::new();
                let mut orc = OrcamentoDeLados::novo(MAXIMO_DE_LADOS, 1);
                self.pecas_do_arco(
                    &m,
                    Ponto2D::novo(c.centro.x, c.centro.y),
                    c.raio,
                    0.0,
                    360.0,
                    true,
                    false,
                    &mut pecas,
                    &mut orc,
                );
                self.emitir_caminho(&base, &pecas, r.tipo, esc);
            }
            Forma2D::Polilinha(p) => self.polilinha(&m, &base, p, r.tipo, esc),
            Forma2D::Solido(s) => self.solido(&m, &base, s),
            Forma2D::Hachura(h) => self.hachura(&m, &base, h),
            Forma2D::TextoMultilinha(t) => self.mtexto(&m, &base, t),
            Forma2D::Texto(t) => {
                self.aviso_de_fonte(&t.estilo);
                self.texto_simples(&m, &base, t);
            }
            Forma2D::Ponto(p) => {
                let q = m.aplicar(Ponto2D::novo(p.posicao.x, p.posicao.y));
                self.segmento(&base, q, q);
            }
            Forma2D::Janela(j) => self.janela(&m, ctx, &base, r.camada.is_none_or(|k| k.ligada), j),
            Forma2D::Chamada(c) => self.chamada(&m, &base, c, r.tipo, esc),
            Forma2D::Guardada { tipo, .. } => {
                let aviso = format!("Entidade {tipo} guardada sem interpretar: não desenhada.");
                self.x.avisar(aviso);
            }
            Forma2D::DefinicaoAtributo(_) => {}
        }
    }

    fn atributo(&mut self, a: &Atributo, ctx: &Ctx<'d>) {
        if !texto_finito(&a.texto) {
            self.avisar("Entidade com número não finito não desenhada.");
            return;
        }
        let Some(r) = self.resolver(ctx, &a.comuns, false, false) else {
            return;
        };
        self.aviso_de_fonte(&a.texto.estilo);
        self.texto_simples(&ctx.m, &r.base, &a.texto);
    }

    // -----------------------------------------------------------------------------------
    // Formas
    // -----------------------------------------------------------------------------------

    /// As peças (em coordenadas finais) de um arco local de `a1` a `a2` graus, anti-horário.
    /// `inverso`: o caminho anda de `a2` para `a1`. Sem semelhança (escala diferente em X e Y) o
    /// arco vira retas.
    #[allow(clippy::too_many_arguments)]
    fn pecas_do_arco(
        &self,
        m: &Matriz2D,
        c: Ponto2D,
        r: f64,
        a1: f64,
        a2: f64,
        cheio: bool,
        inverso: bool,
        saida: &mut Vec<Peca>,
        orc: &mut OrcamentoDeLados,
    ) -> bool {
        if !(r > 0.0) {
            return true;
        }
        let (escala, semelhante) = m.escala_e_semelhanca();
        if !semelhante {
            let varre = if cheio {
                360.0
            } else {
                let v = normalizar(a2 - a1);
                if v == 0.0 { 360.0 } else { v }
            };
            let maior = m.a.hypot(m.c).max(m.b.hypot(m.d));
            let ideal = lados_do_arco(r * maior, varre.to_radians(), self.tol).max(8);
            let minimo = lados_minimos(varre.to_radians()).min(ideal);
            let Some(n) = orc.pedir(ideal, minimo, 1) else {
                return false;
            };
            let ponto = |k: usize| {
                let k = if inverso { n - k } else { k };
                let ang = (a1 + varre * k as f64 / n as f64).to_radians();
                m.aplicar(Ponto2D::novo(c.x + r * ang.cos(), c.y + r * ang.sin()))
            };
            let mut q0 = ponto(0);
            for k in 1..=n {
                let q1 = ponto(k);
                saida.push(Peca::Reta { a: q0, b: q1 });
                q0 = q1;
            }
            return true;
        }
        let centro = m.aplicar(c);
        let raio = r * escala;
        if cheio {
            saida.push(Peca::Arco {
                centro,
                raio,
                inicio: 0.0,
                fim: 360.0,
                inverso: false,
                circulo: true,
            });
            return true;
        }
        let v1 = m.vetor(a1.to_radians().cos(), a1.to_radians().sin());
        let v2 = m.vetor(a2.to_radians().cos(), a2.to_radians().sin());
        let mut inicio = normalizar(v1.y.atan2(v1.x).to_degrees());
        let mut fim = normalizar(v2.y.atan2(v2.x).to_degrees());
        let mut inverso = inverso;
        if m.determinante() < 0.0 {
            // Espelho inverte o sentido: o arco vai do fim ao início.
            std::mem::swap(&mut inicio, &mut fim);
            inverso = !inverso;
        }
        // Um caminho horário (inverso) anda do fim ao início do arco.
        let _ = varredura;
        saida.push(Peca::Arco {
            centro,
            raio,
            inicio,
            fim,
            inverso,
            circulo: false,
        });
        true
    }

    /// Quantos pontos uma entidade pode gerar. Se o que sai é guardado como polígono
    /// (`poligono`), é o teto por entidade, ou o que sobra do teto da montagem se for menos
    /// (para não calcular o que não vai caber). Se não (traços de uma hachura de padrão, pedaços
    /// de uma polilinha fina), só o teto por entidade: o teto de pontos de polígonos da montagem
    /// não tem nada a ver com isso.
    fn limite_de_pontos(&self, poligono: bool) -> usize {
        if poligono {
            self.opcoes
                .teto_de_pontos_por_entidade
                .min(self.opcoes.teto_de_pontos.saturating_sub(self.x.pontos))
        } else {
            self.opcoes.teto_de_pontos_por_entidade
        }
    }

    fn polilinha(
        &mut self,
        m: &Matriz2D,
        base: &Base,
        pl: &Polilinha,
        tipo: Option<&TipoLinha>,
        escala_tipo: f64,
    ) {
        let n = pl.vertices.len();
        if n < 2 {
            return;
        }
        let mut pecas: Vec<Peca> = Vec::new();
        // Orçamento de pontos dos arcos da polilinha (bojo): os vértices retos não amplificam.
        let arcos = pl.vertices.iter().filter(|v| v.bojo != 0.0).count();
        // Só a polilinha com largura gera polígonos (o teto de pontos da montagem).
        let larga = pl.largura_constante > 0.0
            || pl
                .vertices
                .iter()
                .any(|v| v.largura_inicio > 0.0 || v.largura_fim > 0.0);
        let mut orc = OrcamentoDeLados::novo(self.limite_de_pontos(larga), arcos);
        for j in 0..n {
            if self.cheio {
                return;
            }
            let prox = if j + 1 == n {
                if pl.fechada {
                    0
                } else {
                    break;
                }
            } else {
                j + 1
            };
            let (va, vb) = (pl.vertices[j], pl.vertices[prox]);
            let (w0, w1) = if pl.largura_constante > 0.0 {
                (pl.largura_constante, pl.largura_constante)
            } else {
                (va.largura_inicio, va.largura_fim)
            };
            let (dx, dy) = (vb.x - va.x, vb.y - va.y);
            let comp = dx.hypot(dy);
            if comp == 0.0 {
                continue;
            }
            let fino = w0 <= 0.0 && w1 <= 0.0;
            if va.bojo == 0.0 {
                if fino {
                    pecas.push(Peca::Reta {
                        a: m.aplicar(Ponto2D::novo(va.x, va.y)),
                        b: m.aplicar(Ponto2D::novo(vb.x, vb.y)),
                    });
                } else {
                    let (nx, ny) = (-dy / comp, dx / comp);
                    let pts = [
                        Ponto2D::novo(va.x + nx * w0 / 2.0, va.y + ny * w0 / 2.0),
                        Ponto2D::novo(vb.x + nx * w1 / 2.0, vb.y + ny * w1 / 2.0),
                        Ponto2D::novo(vb.x - nx * w1 / 2.0, vb.y - ny * w1 / 2.0),
                        Ponto2D::novo(va.x - nx * w0 / 2.0, va.y - ny * w0 / 2.0),
                    ];
                    let pts: Vec<Ponto2D> = pts.iter().map(|p| m.aplicar(*p)).collect();
                    self.poligono(base, pts, Vec::new());
                }
                continue;
            }
            // Arco pelo bojo: varredura 4 atan(bojo), positivo = anti-horário; centro à
            // esquerda da corda.
            let teta = 4.0 * va.bojo.atan();
            let r = comp * (1.0 + va.bojo * va.bojo) / (4.0 * va.bojo.abs());
            let cx = (va.x + vb.x) / 2.0 - dy * (1.0 - va.bojo * va.bojo) / (4.0 * va.bojo);
            let cy = (va.y + vb.y) / 2.0 + dx * (1.0 - va.bojo * va.bojo) / (4.0 * va.bojo);
            let a1 = (va.y - cy).atan2(va.x - cx);
            if fino {
                // O caminho anda de A a B: anti-horário se o bojo é positivo, senão horário.
                let (i, f, inverso) = if teta > 0.0 {
                    (a1.to_degrees(), (a1 + teta).to_degrees(), false)
                } else {
                    ((a1 + teta).to_degrees(), a1.to_degrees(), true)
                };
                let coube = self.pecas_do_arco(
                    m,
                    Ponto2D::novo(cx, cy),
                    r,
                    i,
                    f,
                    false,
                    inverso,
                    &mut pecas,
                    &mut orc,
                );
                if !coube {
                    break;
                }
                continue;
            }
            // Arco largo: anel de R - W/2 a R + W/2 (o de dentro não passa do centro). Cada lado
            // custa dois pontos (a borda de fora e a de dentro).
            let ideal = lados_do_arco(r + w0.max(w1) / 2.0, teta, self.tol).max(4);
            let Some(q) = orc.pedir(ideal, lados_minimos(teta).max(4).min(ideal), 2) else {
                break;
            };
            let mut pts = vec![Ponto2D::default(); 2 * (q + 1)];
            for k in 0..=q {
                let ang = a1 + teta * k as f64 / q as f64;
                let w = w0 + (w1 - w0) * k as f64 / q as f64;
                let rt = r + w / 2.0;
                let ri = (r - w / 2.0).max(0.0);
                pts[k] = m.aplicar(Ponto2D::novo(cx + rt * ang.cos(), cy + rt * ang.sin()));
                pts[2 * (q + 1) - 1 - k] =
                    m.aplicar(Ponto2D::novo(cx + ri * ang.cos(), cy + ri * ang.sin()));
            }
            self.poligono(base, pts, Vec::new());
        }
        if orc.esgotado {
            self.avisar(
                "Polilinha com arcos demais para o teto de pontos: o resto não foi desenhado.",
            );
        } else if orc.reduzido {
            self.avisar("Polilinha com arcos demais para o teto de pontos: arcos com menos lados.");
        }
        self.emitir_caminho(base, &pecas, tipo, escala_tipo);
    }

    fn solido(&mut self, m: &Matriz2D, base: &Base, s: &Solido) {
        let p = |i: usize| m.aplicar(Ponto2D::novo(s.cantos[i].x, s.cantos[i].y));
        let (c3, c4) = (s.cantos[2], s.cantos[3]);
        let pontos = if (c3.x - c4.x).abs() < 1e-12 && (c3.y - c4.y).abs() < 1e-12 {
            vec![p(0), p(1), p(2)]
        } else {
            vec![p(0), p(1), p(3), p(2)]
        };
        self.poligono(base, pontos, Vec::new());
    }

    /// Trecho de texto local: base em `pb`, direção `rot` (graus), altura e largura locais.
    fn texto(&mut self, m: &Matriz2D, base: &Base, s: &TrechoSimples) {
        if s.valor.is_empty() || !(s.altura > 0.0) {
            return;
        }
        let (si, co) = s.rotacao.to_radians().sin_cos();
        let u = m.vetor(co, si);
        let v = m.vetor(-si, co);
        // Só os primeiros caracteres são desenhados (o resto nunca foi): não copia o texto todo.
        let mut largura = s.largura;
        let texto = match s.valor.char_indices().nth(CARACTERES_POR_TRECHO) {
            Some((corte, _)) => {
                largura *= CARACTERES_POR_TRECHO as f64 / s.valor.chars().count() as f64;
                self.avisar(
                    "Texto com mais de 10000 caracteres: só os primeiros foram desenhados.",
                );
                s.valor[..corte].to_owned()
            }
            None => s.valor.clone(),
        };
        let t = TextoDesenhado {
            texto,
            base: m.aplicar(s.base),
            altura: s.altura * v.x.hypot(v.y),
            largura: largura * u.x.hypot(u.y),
            rotacao: normalizar(u.y.atan2(u.x).to_degrees()),
            espelhado: m.determinante() < 0.0,
        };
        self.por(base, FormaPrimitiva::Texto(t));
    }

    /// Conta `bytes` de texto a ler; `false` (com aviso) se passa do teto de caracteres.
    fn pode_ler_texto(&mut self, bytes: usize) -> bool {
        if self.texto_lido.saturating_add(bytes) > self.opcoes.teto_de_caracteres {
            self.x
                .avisar(aviso_de_teto_de_caracteres(self.opcoes.teto_de_caracteres));
            return false;
        }
        self.texto_lido += bytes;
        true
    }

    fn texto_simples(&mut self, m: &Matriz2D, base: &Base, t: &Texto) {
        if !self.pode_ler_texto(t.valor.len()) {
            return;
        }
        let s = trecho_do_texto_simples(t);
        self.texto(m, base, &s);
    }

    fn mtexto(&mut self, m: &Matriz2D, base: &Base, t: &TextoMultilinha) {
        if !self.pode_ler_texto(t.valor.len()) {
            return;
        }
        self.aviso_de_fonte(&t.estilo);
        let (trechos, cortado) = trechos_do_mtext(t);
        if cortado {
            self.avisar("MTEXT com linhas demais: o resto foi descartado.");
        }
        let (si, co) = t.rotacao.to_radians().sin_cos();
        let local = |x: f64, y: f64| {
            Ponto2D::novo(t.posicao.x + x * co - y * si, t.posicao.y + x * si + y * co)
        };
        for tr in trechos {
            if self.cheio {
                return;
            }
            match tr {
                TrechoLocal::Traco { x1, y1, x2, y2 } => {
                    let (a, b) = (m.aplicar(local(x1, y1)), m.aplicar(local(x2, y2)));
                    self.segmento(base, a, b);
                }
                TrechoLocal::Texto {
                    texto,
                    x,
                    y,
                    altura,
                    largura,
                } => {
                    let s = TrechoSimples {
                        valor: texto,
                        base: local(x, y),
                        rotacao: t.rotacao,
                        altura,
                        largura,
                    };
                    self.texto(m, base, &s);
                }
            }
        }
    }

    fn hachura(&mut self, m: &Matriz2D, base: &Base, h: &Hachura) {
        let (escala, _) = m.escala_e_semelhanca();
        let maior = m.a.hypot(m.c).max(m.b.hypot(m.d));
        let tol_local = if maior > 0.0 {
            self.tol / maior
        } else {
            self.tol
        };
        let _ = escala;
        let pontos = self.limite_de_pontos(h.solida);
        if pontos == 0 {
            // O teto de pontos de polígonos da montagem já foi gasto (e a hachura é um polígono).
            self.x
                .avisar(aviso_de_teto_de_pontos(self.opcoes.teto_de_pontos));
            return;
        }
        let chave = (h as *const Hachura as usize, tol_local.to_bits(), pontos);
        let r = match self.hachuras_calculadas.get(&chave) {
            Some(r) => r.clone(),
            None => {
                let restante = self
                    .opcoes
                    .teto_de_trabalho_da_montagem
                    .saturating_sub(self.trabalho_de_hachura);
                if restante == 0 {
                    self.avisar(&aviso_de_trabalho_da_montagem(
                        self.opcoes.teto_de_trabalho_da_montagem,
                    ));
                    return;
                }
                let limites = hach::LimitesHachura {
                    linhas: self.opcoes.teto_de_linhas_de_hachura,
                    pontos,
                    trabalho: self.opcoes.teto_de_trabalho_de_hachura,
                    trabalho_total: restante,
                };
                let r = Arc::new(hach::calcular_com_limites(h, tol_local, &limites));
                self.trabalho_de_hachura = self.trabalho_de_hachura.saturating_add(r.trabalho);
                let peso = r.peso();
                if self.peso_das_hachuras.saturating_add(peso) <= PESO_DO_CACHE_DE_HACHURAS {
                    self.peso_das_hachuras += peso;
                    self.hachuras_calculadas.insert(chave, r.clone());
                }
                r
            }
        };
        for a in &r.avisos {
            self.avisar(a);
        }
        if r.contorno_cortado {
            self.avisar("Hachura com contorno complexo demais: cortado.");
        }
        if r.simplificada {
            self.avisar(
                "Hachura com contorno complexo demais: curvas desenhadas com menos lados \
                 (teto de pontos).",
            );
        }
        if r.trabalho_cortado {
            self.avisar(
                "Hachura com padrão de trabalho demais (muitas famílias de linhas ou retas contra muitos \
                 lados do contorno): só parte das linhas foi desenhada.",
            );
        }
        if r.sem_trabalho {
            self.avisar(
                "Hachura com contornos ou ilhas de trabalho demais (teto de trabalho): não \
                 desenhada.",
            );
            return;
        }
        if r.sem_contorno {
            if !r.contorno_cortado {
                self.avisar("Hachura sem contorno não desenhada.");
            }
            return;
        }
        if h.solida {
            let mut pontos = Vec::new();
            let mut inicios = Vec::new();
            let varios = r.aneis.len() > 1;
            for anel in &r.aneis {
                if varios {
                    inicios.push(pontos.len());
                }
                pontos.extend(anel.iter().map(|p| m.aplicar(*p)));
            }
            self.poligono(base, pontos, inicios);
            return;
        }
        if h.linhas.is_empty() {
            let aviso = format!(
                "Hachura sem linhas de padrão não desenhada ({}).",
                h.nome_padrao
            );
            self.x.avisar(aviso);
            return;
        }
        for (a, b) in &r.tracos {
            if self.cheio {
                return;
            }
            let (a, b) = (m.aplicar(*a), m.aplicar(*b));
            self.segmento(base, a, b);
        }
        if r.limitada {
            let aviso = format!(
                "Hachura com padrão denso demais: desenhadas só {} linhas ({}).",
                r.tracos.len(),
                h.nome_padrao
            );
            self.x.avisar(aviso);
        }
    }

    fn chamada(
        &mut self,
        m: &Matriz2D,
        base: &Base,
        c: &Chamada,
        tipo: Option<&TipoLinha>,
        escala_tipo: f64,
    ) {
        let pts: Vec<Ponto2D> = c.vertices.iter().map(|v| Ponto2D::novo(v.x, v.y)).collect();
        if pts.len() < 2 {
            return;
        }
        if c.caminho == 1 {
            self.avisar("Chamada de caminho curvo desenhada em retas.");
        }
        let finais: Vec<Ponto2D> = pts.iter().map(|p| m.aplicar(*p)).collect();
        let pecas: Vec<Peca> = finais
            .windows(2)
            .map(|w| Peca::Reta { a: w[0], b: w[1] })
            .collect();
        self.emitir_caminho(base, &pecas, tipo, escala_tipo);
        if !c.seta {
            return;
        }
        // Seta cheia na primeira ponta: comprimento DIMASZ x DIMSCALE, largura 1/3 do comprimento.
        // Estilo que não existe ou não define DIMASZ: o padrão do AutoCAD (0,18), como as cotas.
        let estilo = self.doc.estilo_cota(&c.estilo);
        let (asz, escala) = estilo.map_or((PADRAO_DIMASZ, 1.0), |e| {
            (e.numero(41, PADRAO_DIMASZ), e.numero(40, 1.0))
        });
        // DIMLDRBLK (341): vazio é a seta cheia; `_None` é sem seta. Os outros tipos ainda são
        // desenhados como seta cheia, com aviso.
        let tipo_da_seta = estilo
            .and_then(|e| e.valor(341))
            .map(nome_da_seta)
            .unwrap_or_default();
        match tipo_da_seta.as_str() {
            "" => {}
            "_None" => return,
            outro => self.x.avisar(format!(
                "Seta de chamada {outro} (DIMLDRBLK) desenhada como seta cheia."
            )),
        }
        let tam = asz * if escala > 0.0 { escala } else { 1.0 };
        let Some(seguinte) = pts
            .iter()
            .skip(1)
            .find(|p| p.x != pts[0].x || p.y != pts[0].y)
        else {
            return;
        };
        let (dx, dy) = (seguinte.x - pts[0].x, seguinte.y - pts[0].y);
        let d = dx.hypot(dy);
        if !(tam > 0.0) || !(d > 0.0) {
            return;
        }
        let (ux, uy) = (dx / d, dy / d);
        let centro = Ponto2D::novo(pts[0].x + ux * tam, pts[0].y + uy * tam);
        let (nx, ny) = (-uy * tam / 6.0, ux * tam / 6.0);
        let tri = vec![
            m.aplicar(pts[0]),
            m.aplicar(Ponto2D::novo(centro.x + nx, centro.y + ny)),
            m.aplicar(Ponto2D::novo(centro.x - nx, centro.y - ny)),
        ];
        self.poligono(base, tri, Vec::new());
    }

    // -----------------------------------------------------------------------------------
    // Janela do papel
    // -----------------------------------------------------------------------------------

    /// A borda (se a camada dela está ligada) e o modelo na escala dela, recortado pelo retângulo
    /// ou pelo contorno. A janela 1 é a própria folha: não aparece.
    fn janela(
        &mut self,
        m: &Matriz2D,
        ctx: &Ctx<'d>,
        base: &Base,
        camada_ligada: bool,
        j: &Janela,
    ) {
        if j.numero == 1 {
            return;
        }
        // Recortada por contorno: o contorno é a borda (entidade da folha); o retângulo não
        // aparece.
        let contorno = self.lista_folha.and_then(|l| contorno_da_janela(j, l));
        let mut poligono: Vec<Ponto2D> = Vec::new();
        let mut com_contorno = contorno.is_some();
        // Janela dentro de janela ou de bloco não desenha o modelo (não existe no AutoCAD): o
        // polígono do contorno (até 500 mil pontos) só serviria para o recorte que não vem, e
        // calculá-lo a cada inserção do bloco era o custo sem teto da revisão. Aqui só se vê se o
        // contorno vale como borda.
        let sem_modelo = self.recorte.is_some() || ctx.nivel > 0;
        match contorno {
            Some(e) if sem_modelo => com_contorno = contorno_com_poligono(e),
            Some(e) => {
                let (pol, reduzido, cortado) =
                    poligono_do_contorno_limitado(e, self.tol, self.limite_de_pontos(true));
                poligono = pol;
                if reduzido || cortado {
                    self.avisar(
                        "Janela do papel com contorno de recorte complexo demais: curvas com \
                         menos lados ou contorno cortado (teto de pontos).",
                    );
                }
                if poligono.len() < 3 {
                    self.avisar(
                        "Janela do papel com contorno de recorte de extrusão diferente de \
                         (0,0,1) (ou sem pontos): recortada pelo retângulo.",
                    );
                    com_contorno = false;
                    poligono.clear();
                }
            }
            None if j.contorno.is_some() => self.avisar(
                "Janela do papel com contorno de recorte que não é polilinha nem círculo da \
                 folha: recortada pelo retângulo.",
            ),
            None => {}
        }
        let (hl, ha) = (j.largura / 2.0, j.altura / 2.0);
        let c0 = Ponto2D::novo(j.centro.x - hl, j.centro.y - ha);
        let c1 = Ponto2D::novo(j.centro.x + hl, j.centro.y - ha);
        let c2 = Ponto2D::novo(j.centro.x + hl, j.centro.y + ha);
        let c3 = Ponto2D::novo(j.centro.x - hl, j.centro.y + ha);
        if camada_ligada && !com_contorno {
            for (a, b) in [(c0, c1), (c1, c2), (c2, c3), (c3, c0)] {
                let (a, b) = (m.aplicar(a), m.aplicar(b));
                self.segmento(base, a, b);
            }
        }
        // A janela de vista (etapa 6A) não depende de `altura_vista`: a escala vem da vista.
        let de_vista = j.vista;
        if j.estado == 0
            || !(j.largura > 0.0)
            || !(j.altura > 0.0)
            || (de_vista.is_none() && !(j.altura_vista > 0.0))
        {
            return;
        }
        if j.direcao.x.abs() > 1e-9 || j.direcao.y.abs() > 1e-9 || j.direcao.z <= 0.0 {
            self.avisar(
                "Janela do papel com vista que não é de cima: o modelo não foi desenhado nela.",
            );
            return;
        }
        if sem_modelo {
            // Janela dentro de janela ou de bloco: não existe no AutoCAD.
            return;
        }
        // De onde vem o conteúdo: o modelo do próprio desenho (janela comum) ou os documentos da
        // vista (gerado + desenho livre), na escala da vista.
        let mut da_vista: Option<(Vec<&'d Exibicao>, f64)> = None;
        let v = match de_vista {
            None => matriz_da_janela(j),
            Some(id) => {
                let conteudo = self.vistas.and_then(|mapa| mapa.get(&id));
                match conteudo {
                    Some(ConteudoDaVista::Pronto {
                        exibicoes,
                        denominador,
                    }) => {
                        let mm = mm_por_unidade(self.doc.unidade);
                        let s = 1.0 / (f64::from(*denominador) * mm);
                        if !(s.is_finite() && s > 0.0) {
                            return;
                        }
                        da_vista = Some((exibicoes.clone(), s));
                        matriz_da_janela_com_escala(j, s)
                    }
                    // Só a borda: não gerada (fora da área visível), indisponível (o motivo está
                    // nos avisos de quem montou o mapa) ou sem mapa (montagem sem vistas).
                    Some(ConteudoDaVista::Adiada) | Some(ConteudoDaVista::Indisponivel(_)) => {
                        return;
                    }
                    None => {
                        self.avisar(
                            "Janela do papel com vista, numa montagem sem vistas: só a borda foi \
                             desenhada.",
                        );
                        return;
                    }
                }
            }
        };
        let (a, b) = (m.aplicar(c0), m.aplicar(c2));
        let mut min = Ponto2D::novo(a.x.min(b.x), a.y.min(b.y));
        let mut max = Ponto2D::novo(a.x.max(b.x), a.y.max(b.y));
        let mut arc_poligono = None;
        if com_contorno {
            let pol: Vec<Ponto2D> = poligono.iter().map(|p| m.aplicar(*p)).collect();
            if pol.len() >= 3 {
                let (mut p0, mut p2) = (pol[0], pol[0]);
                for q in &pol[1..] {
                    p0.x = p0.x.min(q.x);
                    p0.y = p0.y.min(q.y);
                    p2.x = p2.x.max(q.x);
                    p2.y = p2.y.max(q.y);
                }
                // O retângulo vira a caixa do polígono dentro do retângulo da janela.
                min = Ponto2D::novo(min.x.max(p0.x), min.y.max(p0.y));
                max = Ponto2D::novo(max.x.min(p2.x), max.y.min(p2.y));
                arc_poligono = Some(Arc::new(pol));
            }
        }
        let antes = self.recorte.take();
        let antes_congeladas = self.congeladas_da_janela.take();
        self.recorte = Some(RecorteAtual {
            min,
            max,
            poligono: arc_poligono,
        });
        self.congeladas_da_janela = Some(j.camadas_congeladas.clone());
        let filho = Ctx {
            m: m.compor(&v),
            camada_pai: None,
            cor_pai: CorExibicao::de_aci(7),
            espessura_pai: ESPESSURA_DE_LINHA_PADRAO,
            tipo_pai: None,
            nivel: ctx.nivel + 1,
        };
        match da_vista {
            None => {
                let doc = self.doc;
                self.lista(&doc.modelo, &filho);
            }
            Some((exibicoes, escala)) => {
                let giro = j.giro;
                let m = filho.m;
                for x in exibicoes {
                    for p in &x.primitivas {
                        if self.cheio {
                            break;
                        }
                        self.primitiva_da_vista(p, &m, escala, giro);
                    }
                }
            }
        }
        self.recorte = antes;
        self.congeladas_da_janela = antes_congeladas;
    }

    /// Uma primitiva de uma vista (em mm do modelo, já resolvida: camada, cor, espessura) posta no
    /// papel pela matriz `m` da janela (semelhança: escala `escala` e giro `giro`, sem espelho),
    /// com o recorte e as camadas congeladas da janela. Passa pelos mesmos tetos e conferências de
    /// [`Montador::por`].
    fn primitiva_da_vista(&mut self, p: &Primitiva, m: &Matriz2D, escala: f64, giro: f64) {
        if self
            .congeladas_da_janela
            .as_ref()
            .is_some_and(|l| l.iter().any(|n| mesmo_nome(n, &p.camada)))
        {
            return;
        }
        let forma = match &p.forma {
            FormaPrimitiva::Segmento { a, b } => FormaPrimitiva::Segmento {
                a: m.aplicar(*a),
                b: m.aplicar(*b),
            },
            FormaPrimitiva::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                circulo,
            } => FormaPrimitiva::Arco {
                centro: m.aplicar(*centro),
                raio: raio * escala,
                angulo_inicio: normalizar(angulo_inicio + giro),
                angulo_fim: normalizar(angulo_fim + giro),
                circulo: *circulo,
            },
            FormaPrimitiva::Poligono {
                pontos,
                inicio_aneis,
            } => FormaPrimitiva::Poligono {
                pontos: pontos.iter().map(|q| m.aplicar(*q)).collect(),
                inicio_aneis: inicio_aneis.clone(),
            },
            FormaPrimitiva::Texto(t) => FormaPrimitiva::Texto(TextoDesenhado {
                texto: t.texto.clone(),
                base: m.aplicar(t.base),
                altura: t.altura * escala,
                largura: t.largura * escala,
                rotacao: t.rotacao + giro,
                espelhado: t.espelhado,
            }),
        };
        let base = Base {
            camada: p.camada.clone(),
            cor: p.cor,
            espessura: p.espessura,
        };
        self.por(&base, forma);
    }
}
