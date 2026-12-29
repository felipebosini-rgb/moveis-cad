//! Leitor de DXF em texto (R12 a R2018).
//!
//! O arquivo vira uma lista de pares código/valor; cada seção é percorrida sobre essa lista,
//! sem copiar o texto (os valores são fatias do arquivo). Nenhuma contagem lida do arquivo
//! decide sozinha um tamanho de alocação: tudo é limitado pelo que ainda resta de pares, então
//! um arquivo adulterado dá erro ou um documento menor, nunca pânico nem falta de memória.

use std::collections::{HashMap, HashSet};

use modelo::Id;

use super::gravacao::MARCA_ASSOCIATIVA;
use super::grupos::{
    MotivoGrupo, TIPOS_GUARDADOS, codigo_inteiro, inteiro_valido, valor_valido,
    variavel_de_cota_valida,
};
use super::texto::{cp1252_para_utf8, decodificar_u, utf8_valido_com_acento};
use super::{Avisos, ErroDxf, Leitura, OpcoesLeitura};
use crate::documento::{
    Arco, Atributo, Bloco, BordaHachura, Camada, Chamada, Circulo, ContornoHachura, Cota,
    DefinicaoAtributo, Documento2D, Entidade2D, EstiloCota, EstiloTexto, Folha, Forma2D, GrupoDxf,
    Hachura, Insercao, Janela, LigacaoCota, Linha, LinhaPadrao, Polilinha, Ponto2D, PontoCad,
    Propriedades, Solido, Texto, TextoMultilinha, TipoCota, TipoLinha, VerticePoli, Vetor3D,
    codigo_de_estilo_cota, codigo_de_seta, contorno_valido, fator_de_escala_linear, mesmo_nome,
};

// ---------------------------------------------------------------------------------------
// Números e texto crus
// ---------------------------------------------------------------------------------------

/// Tira os bytes de controle e espaços das pontas (como o `Trim` do Pascal).
fn aparar(b: &[u8]) -> &[u8] {
    let mut ini = 0;
    let mut fim = b.len();
    while ini < fim && b[ini] <= b' ' {
        ini += 1;
    }
    while fim > ini && b[fim - 1] <= b' ' {
        fim -= 1;
    }
    &b[ini..fim]
}

fn para_texto(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// O valor, sem espaços nas pontas, é igual ao texto sem diferença de maiúsculas e minúsculas.
fn mesmo_texto(b: &[u8], texto: &str) -> bool {
    aparar(b).eq_ignore_ascii_case(texto.as_bytes())
}

fn maiusculas(b: &[u8]) -> String {
    para_texto(aparar(b)).to_uppercase()
}

fn val_inteiro(b: &[u8]) -> Option<i32> {
    let t = std::str::from_utf8(aparar(b)).ok()?;
    let digitos = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digitos.is_empty() || !digitos.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    t.parse::<i32>().ok()
}

fn val_real(b: &[u8]) -> Option<f64> {
    let t = aparar(b);
    if t.is_empty()
        || !t.iter().any(u8::is_ascii_digit)
        || !t
            .iter()
            .all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    let v: f64 = std::str::from_utf8(t).ok()?.parse().ok()?;
    v.is_finite().then_some(v)
}

/// Inteiro como o leitor aceita: inteiro decimal, ou número com ponto ou expoente arredondado
/// (par mais próximo), dentro do `Integer` de 32 bits.
fn val_inteiro_ou_real(b: &[u8]) -> Option<i32> {
    val_inteiro(b).or_else(|| {
        let d = val_real(b)?;
        (d.abs() <= f64::from(i32::MAX)).then(|| d.round_ties_even() as i32)
    })
}

/// O valor de um grupo cru guardado (sem interpretar), sem espaços nas pontas. Em código de
/// inteiro, o inteiro escrito como real (`8.0`, `1e1`) vira o inteiro (`8`), como `val_inteiro_ou_real`
/// o aceita em qualquer outra entidade; o que nem assim é número fica como veio, para a
/// conferência recusar.
fn normalizar_valor(codigo: i32, b: &[u8]) -> String {
    let t = para_texto(aparar(b));
    if codigo_inteiro(codigo)
        && !inteiro_valido(&t)
        && let Some(n) = val_inteiro_ou_real(b)
    {
        return n.to_string();
    }
    t
}

/// O texto do tipo da entidade (`0 LINE`): sem espaços e em maiúsculas.
fn comeca_com_ci(nome: &str, prefixo: &str) -> bool {
    nome.len() >= prefixo.len()
        && nome.as_bytes()[..prefixo.len()].eq_ignore_ascii_case(prefixo.as_bytes())
}

// ---------------------------------------------------------------------------------------
// Estruturas do leitor
// ---------------------------------------------------------------------------------------

/// Código de um par cuja linha de código não é um inteiro (só no modo de recuperação).
const CODIGO_INVALIDO: i32 = i32::MIN;

struct Par<'a> {
    codigo: i32,
    valor: &'a [u8],
    /// Número da linha do valor no arquivo (começa em 1).
    linha: usize,
}

/// LAYOUT lido do OBJECTS: vira folha depois, quando os blocos do papel já foram lidos.
struct LayoutLido {
    nome: String,
    ordem: i32,
    handle_bloco: String,
    grupos: Vec<GrupoDxf>,
}

/// Janela com camadas congeladas ou contorno por handle, a resolver no fim da leitura.
struct JanelaPendente {
    janela: Id<Entidade2D>,
    congeladas: Vec<String>,
    contorno: String,
}

#[derive(Clone, Default)]
struct PontaLida {
    handle: String,
    ligacao: LigacaoCota,
    /// `false`: referência que o programa não trata (332, 74, 301...).
    tratada: bool,
}

#[derive(Clone, Default)]
struct AssociacaoLida {
    handle_cota: String,
    bits: i32,
    espaco: i32,
    rotacao: i32,
    pontas: [PontaLida; 4],
}

/// Para onde vão as entidades que se lê.
#[derive(Clone)]
enum Destino {
    Modelo,
    Bloco(usize),
    /// Bloco do espaço do papel (`*Paper_Space...`), pela chave em maiúsculas.
    Papel(String),
    /// Bloco não lido (referência externa ou nome repetido): lê e joga fora.
    Descarte,
}

/// Onde uma entidade ficou, para as ligações das cotas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListaRef {
    Modelo,
    Folha(usize),
}

struct Leitor<'a> {
    pares: Vec<Par<'a>>,
    /// Modo de recuperação (ver [`OpcoesLeitura`]).
    recuperar: bool,
    /// Pares com código inválido que caíram dentro de um item pulado (e já foram avisados).
    invalidos_avisados: usize,
    doc: Documento2D,
    utf8: bool,
    /// Algum texto de arquivo UTF-8 tinha bytes inválidos (lidos como 1252).
    utf8_invalido: std::cell::Cell<bool>,
    avisos: Avisos,
    ignoradas: HashMap<String, usize>,
    no_papel: usize,
    avisou_associativa: bool,
    avisou_ajuste_cota: bool,
    avisou_recorte: bool,
    /// O arquivo trouxe o DIMSTYLE Standard.
    leu_standard: bool,
    /// Os nomes (em minúsculas) dos blocos já lidos: a busca por nome em `doc.blocos` a cada BLOCK
    /// é linear e, com milhares de blocos (o `*D` de cada cota), quadrática.
    blocos_lidos: HashSet<String>,
    /// Handle do BLOCK_RECORD (maiúsculas) -> nome; montado na primeira consulta.
    nomes_de_bloco: Option<HashMap<String, String>>,
    /// Handle do STYLE (maiúsculas) -> nome; montado na primeira consulta.
    nomes_de_estilo: Option<HashMap<String, String>>,
    /// Entidades do papel por bloco (`*PAPER_SPACE`, `*PAPER_SPACE0`...), pelo nome em maiúsculas.
    papel_por_bloco: HashMap<String, Vec<Entidade2D>>,
    layouts: Vec<LayoutLido>,
    camada_por_handle: HashMap<String, String>,
    papel_por_handle: HashMap<String, Id<Entidade2D>>,
    pendentes: Vec<JanelaPendente>,
    ultima_congeladas: Vec<String>,
    ultimo_contorno: String,
    entidade_por_handle: HashMap<String, Id<Entidade2D>>,
    associacoes: Vec<AssociacaoLida>,
    /// A camada atual do cabeçalho (`$CLAYER`), resolvida contra a tabela no fim da leitura.
    clayer: Option<String>,
    /// O arquivo traz a marca de documento associativo sem nenhum `DIMASSOC` (XRECORD que o
    /// gravador escreve; ver `gravacao::MARCA_ASSOCIATIVA`).
    marca_associativa: bool,
    /// Handle (maiúsculas) da anotação da última chamada lida (grupo 340).
    ultima_anotacao: String,
    /// Chamadas lidas com anotação: o `Id` da chamada e o handle da anotação, resolvidos no fim.
    chamadas_pendentes: Vec<(Id<Entidade2D>, String)>,
}

/// Lê um DXF em texto. Devolve o documento e os avisos do que não foi lido ou foi ajustado.
/// Modo estrito: valor ilegível ou código de grupo inválido é erro (ver [`ler_dxf_com`]).
pub fn ler_dxf(dados: &[u8]) -> Result<Leitura, ErroDxf> {
    ler_dxf_com(dados, &OpcoesLeitura::default())
}

/// Lê um DXF em texto com as opções dadas. Com `recuperar`, a entidade, o registro de tabela
/// ou o objeto com valor numérico ilegível, ou com um código de grupo inválido dentro dele, é
/// pulado, e o aviso diz o que foi pulado e em que linha; o resto abre. Estrutura quebrada
/// (arquivo binário, vazio ou que acaba no meio de um par, seção sem nome, valor ilegível no
/// cabeçalho ou no cabeçalho de um bloco) continua sendo erro.
pub fn ler_dxf_com(dados: &[u8], opcoes: &OpcoesLeitura) -> Result<Leitura, ErroDxf> {
    let pares = separar(dados, opcoes.recuperar)?;
    Leitor {
        pares,
        recuperar: opcoes.recuperar,
        invalidos_avisados: 0,
        nomes_de_estilo: None,
        doc: Documento2D::novo(),
        utf8: false,
        utf8_invalido: std::cell::Cell::new(false),
        avisos: Avisos::default(),
        ignoradas: HashMap::new(),
        no_papel: 0,
        avisou_associativa: false,
        avisou_ajuste_cota: false,
        avisou_recorte: false,
        leu_standard: false,
        blocos_lidos: HashSet::new(),
        nomes_de_bloco: None,
        papel_por_bloco: HashMap::new(),
        layouts: Vec::new(),
        camada_por_handle: HashMap::new(),
        papel_por_handle: HashMap::new(),
        pendentes: Vec::new(),
        ultima_congeladas: Vec::new(),
        ultimo_contorno: String::new(),
        entidade_por_handle: HashMap::new(),
        associacoes: Vec::new(),
        clayer: None,
        marca_associativa: false,
        ultima_anotacao: String::new(),
        chamadas_pendentes: Vec::new(),
    }
    .ler()
}

/// A lista de entidades de número `n` na ordem de [`Documento2D::listas`]: o modelo, os blocos e
/// as folhas.
fn lista_numero_mut(doc: &mut Documento2D, n: usize) -> &mut Vec<Entidade2D> {
    let blocos = doc.blocos.len();
    if n == 0 {
        &mut doc.modelo
    } else if n <= blocos {
        &mut doc.blocos[n - 1].entidades
    } else {
        &mut doc.folhas[n - 1 - blocos].entidades
    }
}

/// Divide o arquivo em pares código/valor.
fn separar(dados: &[u8], recuperar: bool) -> Result<Vec<Par<'_>>, ErroDxf> {
    if dados.starts_with(b"AutoCAD Binary DXF") {
        return Err(ErroDxf::Binario);
    }
    let dados = dados.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(dados);
    let mut linhas: Vec<&[u8]> = dados
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        .collect();
    // Linhas vazias no fim não contam.
    while linhas.last().is_some_and(|l| aparar(l).is_empty()) {
        linhas.pop();
    }
    if linhas.is_empty() {
        return Err(ErroDxf::Vazio);
    }
    if linhas.len() % 2 == 1 {
        return Err(ErroDxf::Incompleto {
            linha: linhas.len(),
        });
    }
    let mut pares = Vec::with_capacity(linhas.len() / 2);
    for (i, par) in linhas.as_chunks::<2>().0.iter().enumerate() {
        let codigo = match val_inteiro(par[0]) {
            Some(c) => c,
            None if recuperar => CODIGO_INVALIDO,
            None => {
                return Err(ErroDxf::CodigoInvalido {
                    linha: 2 * i + 1,
                    texto: para_texto(par[0]),
                });
            }
        };
        pares.push(Par {
            codigo,
            valor: par[1],
            linha: 2 * i + 2,
        });
    }
    Ok(pares)
}

// ---------------------------------------------------------------------------------------
// Leitor
// ---------------------------------------------------------------------------------------

impl<'a> Leitor<'a> {
    fn n(&self) -> usize {
        self.pares.len()
    }

    fn avisar(&mut self, texto: impl Into<String>) {
        self.avisos.avisar(texto);
    }

    fn descobrir_codificacao(&mut self) {
        let mut versao = String::new();
        let mut pagina = String::new();
        for i in 0..self.n().saturating_sub(1) {
            if self.pares[i].codigo != 9 {
                if self.pares[i].codigo == 0 && self.pares[i].valor == b"ENDSEC" {
                    break;
                }
                continue;
            }
            if self.pares[i].valor == b"$ACADVER" {
                versao = para_texto(aparar(self.pares[i + 1].valor));
            } else if self.pares[i].valor == b"$DWGCODEPAGE" {
                pagina = para_texto(aparar(self.pares[i + 1].valor));
            }
        }
        // Do AutoCAD 2007 (AC1021) em diante o DXF é UTF-8.
        self.utf8 = !versao.is_empty() && versao.to_uppercase().as_str() >= "AC1021";
        self.doc.versao_lida = versao;
        if !self.utf8 && !pagina.is_empty() && !pagina.eq_ignore_ascii_case("ANSI_1252") {
            self.avisar(format!("Página de código {pagina} lida como ANSI_1252."));
        }
    }

    fn texto_de(&self, valor: &[u8]) -> String {
        let t = if self.utf8 {
            match std::str::from_utf8(valor) {
                Ok(t) => t.to_owned(),
                Err(_) => {
                    // Arquivo que diz ser UTF-8 e não é: os bytes são lidos como 1252 (como o
                    // programa original), nunca trocados por U+FFFD; um aviso diz isso.
                    self.utf8_invalido.set(true);
                    cp1252_para_utf8(valor)
                }
            }
        } else if utf8_valido_com_acento(valor) {
            para_texto(valor)
        } else {
            cp1252_para_utf8(valor)
        };
        decodificar_u(&t)
    }

    fn texto(&self, k: usize) -> String {
        self.texto_de(self.pares[k].valor)
    }

    fn numero(&self, k: usize) -> Result<f64, ErroDxf> {
        let p = &self.pares[k];
        val_real(p.valor).ok_or_else(|| ErroDxf::NumeroInvalido {
            linha: p.linha,
            texto: para_texto(p.valor),
            grupo: p.codigo,
        })
    }

    fn inteiro(&self, k: usize) -> Result<i32, ErroDxf> {
        let p = &self.pares[k];
        val_inteiro_ou_real(p.valor).ok_or_else(|| ErroDxf::InteiroInvalido {
            linha: p.linha,
            texto: para_texto(p.valor),
            grupo: p.codigo,
        })
    }

    fn eh(&self, i: usize, codigo: i32, valor: &str) -> bool {
        i < self.n() && self.pares[i].codigo == codigo && mesmo_texto(self.pares[i].valor, valor)
    }

    fn fim_do_grupo(&self, a: usize) -> usize {
        let mut r = a;
        while r < self.n() && self.pares[r].codigo != 0 {
            r += 1;
        }
        r
    }

    fn ignorar(&mut self, tipo: &str) {
        *self.ignoradas.entry(tipo.to_owned()).or_insert(0) += 1;
    }

    /// Handle (maiúsculas) -> nome de cada registro de tabela do tipo dado (`BLOCK_RECORD`,
    /// `STYLE`), varrendo o arquivo todo: a tabela pode vir depois de quem a cita.
    fn nomes_por_handle(&self, tipo: &str) -> HashMap<String, String> {
        let mut mapa = HashMap::new();
        for k in 0..self.n().saturating_sub(1) {
            if !self.eh(k, 0, tipo) {
                continue;
            }
            let mut nome_reg = String::new();
            let mut handle1 = String::new();
            let mut j = k + 1;
            while j < self.n() && self.pares[j].codigo != 0 {
                match self.pares[j].codigo {
                    5 => handle1 = maiusculas(self.pares[j].valor),
                    2 => nome_reg = self.texto(j),
                    _ => {}
                }
                j += 1;
            }
            if !handle1.is_empty() && !nome_reg.is_empty() {
                mapa.insert(handle1, nome_reg);
            }
        }
        mapa
    }

    /// Nome do bloco pelo handle do BLOCK_RECORD. Handle 0 ou vazio = nenhum bloco (seta cheia):
    /// `Some("")`. A tabela BLOCK_RECORD vem depois da DIMSTYLE, por isso o mapa é montado na
    /// primeira consulta, varrendo o arquivo todo.
    fn nome_do_bloco(&mut self, handle: &[u8]) -> Option<String> {
        let h = maiusculas(handle);
        if h.is_empty() || h == "0" {
            return Some(String::new());
        }
        if self.nomes_de_bloco.is_none() {
            self.nomes_de_bloco = Some(self.nomes_por_handle("BLOCK_RECORD"));
        }
        self.nomes_de_bloco
            .as_ref()
            .and_then(|m| m.get(&h))
            .cloned()
    }

    /// Nome do estilo de texto pelo handle do STYLE (o DIMTXSTY, grupo 340 do DIMSTYLE e do
    /// ajuste da cota). Handle 0 ou vazio = `Standard`. `None`: nenhum STYLE com esse handle.
    fn nome_do_estilo_texto(&mut self, handle: &[u8]) -> Option<String> {
        let h = maiusculas(handle);
        if h.is_empty() || h == "0" {
            return Some("Standard".to_owned());
        }
        if self.nomes_de_estilo.is_none() {
            self.nomes_de_estilo = Some(self.nomes_por_handle("STYLE"));
        }
        self.nomes_de_estilo
            .as_ref()
            .and_then(|m| m.get(&h))
            .cloned()
    }

    /// Fim da entidade que começa em `ini` (o `0 TIPO`), com o que vem preso a ela: os ATTRIB
    /// e o SEQEND da inserção, os VERTEX e o SEQEND da polilinha antiga.
    fn fim_da_entidade(&self, ini: usize) -> usize {
        let mut f = self.fim_do_grupo(ini + 1);
        let sub = if self.eh(ini, 0, "INSERT") {
            "ATTRIB"
        } else if self.eh(ini, 0, "POLYLINE") {
            "VERTEX"
        } else {
            return f;
        };
        while self.eh(f, 0, sub) {
            f = self.fim_do_grupo(f + 1);
        }
        if self.eh(f, 0, "SEQEND") {
            f = self.fim_do_grupo(f + 1);
        }
        f
    }

    /// Roda `f` sobre o item que ocupa os pares de `ini` a `fim`. No modo estrito é só `f`. No
    /// modo de recuperação, o item com código de grupo inválido, ou cujo valor `f` não consegue
    /// ler, é pulado com um aviso que diz o que foi e em que linha; devolve `false` se pulou.
    fn tolerar(
        &mut self,
        o_que: &str,
        ini: usize,
        fim: usize,
        f: impl FnOnce(&mut Self) -> Result<(), ErroDxf>,
    ) -> Result<bool, ErroDxf> {
        if !self.recuperar {
            f(self)?;
            return Ok(true);
        }
        let linha = self.pares[ini].linha;
        let ruins: Vec<usize> = (ini..fim)
            .filter(|&k| self.pares[k].codigo == CODIGO_INVALIDO)
            .collect();
        if let Some(&k) = ruins.first() {
            self.invalidos_avisados += ruins.len();
            let l = self.pares[k].linha - 1;
            self.avisar(format!(
                "Recuperação: item pulado, {o_que} na linha {linha}: código de grupo inválido na linha {l}."
            ));
            return Ok(false);
        }
        match f(self) {
            Ok(()) => Ok(true),
            Err(
                e @ (ErroDxf::NumeroInvalido { .. }
                | ErroDxf::InteiroInvalido { .. }
                | ErroDxf::BordaDeHachuraDesconhecida { .. }),
            ) => {
                self.avisar(format!(
                    "Recuperação: item pulado, {o_que} na linha {linha}: {e}"
                ));
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    fn pular_ate(&mut self, i: &mut usize, valor: &str) {
        while *i < self.n() && !self.eh(*i, 0, valor) {
            *i += 1;
        }
        if *i < self.n() {
            *i = self.fim_do_grupo(*i + 1);
        }
    }

    fn ler(mut self) -> Result<Leitura, ErroDxf> {
        self.descobrir_codificacao();
        let mut i = 0;
        while i < self.n() {
            if self.eh(i, 0, "EOF") {
                break;
            }
            if !self.eh(i, 0, "SECTION") {
                i += 1;
                continue;
            }
            i += 1;
            if i >= self.n() || self.pares[i].codigo != 2 {
                return Err(ErroDxf::SecaoSemNome {
                    linha: self.pares[i - 1].linha,
                });
            }
            let nome = maiusculas(self.pares[i].valor);
            i += 1;
            match nome.as_str() {
                "HEADER" => self.ler_cabecalho(&mut i)?,
                "TABLES" => {
                    self.ler_tabelas(&mut i)?;
                    // Arquivo com tabelas e sem o DIMSTYLE Standard: o documento fica sem ele e
                    // é gravado sem ele.
                    if !self.leu_standard {
                        self.doc
                            .estilos_cota
                            .retain(|e| !e.nome.eq_ignore_ascii_case("Standard"));
                    }
                }
                "BLOCKS" => self.ler_blocos(&mut i)?,
                "ENTITIES" => self.ler_entidades(&mut i, &Destino::Modelo, "ENDSEC")?,
                "OBJECTS" => self.ler_objetos(&mut i)?,
                _ => self.pular_ate(&mut i, "ENDSEC"),
            }
        }
        self.montar_folhas();
        self.resolver_janelas();
        self.resolver_associacoes();
        self.resolver_chamadas();
        self.resolver_camada_atual();
        if self.utf8_invalido.get() {
            self.avisar(
                "Texto com bytes que não são UTF-8 válido num arquivo UTF-8 (AC1021 ou mais novo): \
                 lido como ANSI_1252.",
            );
        }
        for nome in crate::documento::blocos_com_referencia_circular(&self.doc) {
            self.avisar(super::conferencia::aviso_de_bloco_circular(&nome));
        }
        if !self.ignoradas.is_empty() {
            let mut lista: Vec<String> = self
                .ignoradas
                .iter()
                .map(|(tipo, qtd)| format!("{tipo}: {qtd}"))
                .collect();
            lista.sort_by_cached_key(|s| s.to_lowercase());
            let resumo = lista.join(", ");
            self.avisar(format!(
                "Entidades não lidas nesta versão (tipo: quantidade): {resumo}."
            ));
        }
        if self.recuperar {
            let invalidos = self
                .pares
                .iter()
                .filter(|p| p.codigo == CODIGO_INVALIDO)
                .count();
            if invalidos > self.invalidos_avisados {
                let q = invalidos - self.invalidos_avisados;
                self.avisar(format!(
                    "Recuperação: {q} linha(s) com código de grupo inválido fora de entidades, \
                     ignorada(s)."
                ));
            }
        }
        if self.no_papel > 0 {
            let q = self.no_papel;
            self.avisar(format!(
                "{q} entidade(s) marcada(s) como espaço do papel dentro de bloco comum não lidas."
            ));
        }
        Ok(Leitura {
            documento: self.doc,
            avisos: self.avisos.para_lista(),
        })
    }

    fn ler_cabecalho(&mut self, i: &mut usize) -> Result<(), ErroDxf> {
        let mut nome = String::new();
        while *i < self.n() && !self.eh(*i, 0, "ENDSEC") {
            let codigo = self.pares[*i].codigo;
            if codigo == 9 {
                nome = para_texto(aparar(self.pares[*i].valor));
            } else if nome == "$INSUNITS" && codigo == 70 {
                self.doc.unidade = self.inteiro(*i)?;
            } else if nome == "$LTSCALE" && codigo == 40 {
                self.doc.escala_tipos_linha = self.numero(*i)?;
            } else if nome == "$CLAYER" && codigo == 8 {
                self.clayer = Some(self.texto(*i));
            }
            *i += 1;
        }
        *i += 1;
        Ok(())
    }

    fn ler_tabelas(&mut self, i: &mut usize) -> Result<(), ErroDxf> {
        while *i < self.n() && !self.eh(*i, 0, "ENDSEC") {
            if self.eh(*i, 0, "TABLE") {
                let mut tabela = String::new();
                if *i + 1 < self.n() && self.pares[*i + 1].codigo == 2 {
                    tabela = maiusculas(self.pares[*i + 1].valor);
                }
                *i = self.fim_do_grupo(*i + 1);
                while *i < self.n() && !self.eh(*i, 0, "ENDTAB") && !self.eh(*i, 0, "ENDSEC") {
                    let b = self.fim_do_grupo(*i + 1);
                    let o_que = format!("registro da tabela {tabela}");
                    let (a, tabela_ref) = (*i + 1, tabela.as_str());
                    self.tolerar(&o_que, *i, b, |l| l.ler_registro(tabela_ref, a, b))?;
                    *i = b;
                }
                if self.eh(*i, 0, "ENDTAB") {
                    *i = self.fim_do_grupo(*i + 1);
                }
            } else {
                *i += 1;
            }
        }
        *i += 1;
        Ok(())
    }

    fn ler_registro(&mut self, tabela: &str, a: usize, b: usize) -> Result<(), ErroDxf> {
        if !matches!(tabela, "LAYER" | "LTYPE" | "STYLE" | "DIMSTYLE") {
            return Ok(());
        }
        let mut nome = String::new();
        let mut flags = 0;
        for k in a..b {
            match self.pares[k].codigo {
                2 => nome = self.texto(k),
                70 => flags = self.inteiro(k)?,
                _ => {}
            }
        }
        // Registro dependente de referência externa (nome com |) fica de fora.
        if nome.is_empty() || flags & 16 != 0 {
            return Ok(());
        }
        match tabela {
            "LAYER" => self.registro_camada(&nome, flags, a, b),
            "LTYPE" => self.registro_tipo_linha(&nome, a, b),
            "DIMSTYLE" => self.registro_estilo_cota(&nome, a, b),
            _ => self.registro_estilo_texto(&nome, flags, a, b),
        }
    }

    fn registro_camada(
        &mut self,
        nome: &str,
        flags: i32,
        a: usize,
        b: usize,
    ) -> Result<(), ErroDxf> {
        // Monta a camada à parte e só a põe no documento no fim: um valor ilegível (modo de
        // recuperação) não deixa uma camada pela metade.
        let mut camada = self
            .doc
            .camada(nome)
            .cloned()
            .unwrap_or_else(|| Camada::nova(nome));
        let nome_final = camada.nome.clone();
        camada.congelada = flags & 1 != 0;
        camada.travada = flags & 4 != 0;
        for k in a..b {
            match self.pares[k].codigo {
                62 => {
                    let cor = self.inteiro(k)?;
                    camada.ligada = cor >= 0;
                    camada.cor = cor.saturating_abs();
                }
                420 => camada.cor_rgb = Some((self.inteiro(k)? as u32) & 0xFF_FFFF),
                6 => camada.tipo_linha = self.texto(k),
                370 => camada.espessura = self.inteiro(k)?,
                290 => camada.imprime = self.inteiro(k)? != 0,
                _ => {}
            }
        }
        if let Some(k) = (a..b).find(|&k| self.pares[k].codigo == 5) {
            self.camada_por_handle
                .insert(maiusculas(self.pares[k].valor), nome_final.clone());
        }
        match self.doc.camada_mut(&nome_final) {
            Some(c) => *c = camada,
            None => self.doc.camadas.push(camada),
        }
        Ok(())
    }

    fn registro_tipo_linha(&mut self, nome: &str, a: usize, b: usize) -> Result<(), ErroDxf> {
        if nome.eq_ignore_ascii_case("ByBlock") || nome.eq_ignore_ascii_case("ByLayer") {
            return Ok(());
        }
        let mut tipo = self
            .doc
            .tipo_linha(nome)
            .cloned()
            .unwrap_or_else(|| TipoLinha::novo(nome));
        let existia = self.doc.tipo_linha(nome).is_some();
        let mut elementos = Vec::new();
        let mut complexo = false;
        for k in a..b {
            match self.pares[k].codigo {
                3 => tipo.descricao = self.texto(k),
                49 => elementos.push(self.numero(k)?),
                74 if self.inteiro(k)? != 0 => complexo = true,
                _ => {}
            }
        }
        tipo.elementos = elementos;
        if existia {
            if let Some(t) = self
                .doc
                .tipos_linha
                .iter_mut()
                .find(|t| mesmo_nome(&t.nome, nome))
            {
                *t = tipo;
            }
        } else {
            self.doc.tipos_linha.push(tipo);
        }
        if complexo {
            self.avisar(format!(
                "Tipo de linha {nome} tem texto ou forma; só os traços foram lidos."
            ));
        }
        Ok(())
    }

    fn registro_estilo_cota(&mut self, nome: &str, a: usize, b: usize) -> Result<(), ErroDxf> {
        if nome.eq_ignore_ascii_case("Standard") {
            self.leu_standard = true;
        }
        let mut ec = match self.doc.estilo_cota(nome) {
            // O que o arquivo não diz vale o padrão do AutoCAD, não o do programa.
            Some(existente) => EstiloCota::novo(existente.nome.clone()),
            None => EstiloCota::novo(nome),
        };
        for k in a..b {
            let codigo = self.pares[k].codigo;
            if codigo >= 1000 {
                break;
            }
            if codigo_de_estilo_cota(codigo) {
                if codigo == 3 || codigo == 4 {
                    ec.definir(codigo, self.texto(k));
                } else {
                    // Inteiro escrito como real ("271 / 2.0") vira o inteiro; valor que não é
                    // número é descartado, com aviso (o gravador não o levaria de volta).
                    let valor = normalizar_valor(codigo, self.pares[k].valor);
                    match variavel_de_cota_valida(codigo, &valor) {
                        Ok(()) => ec.definir(codigo, valor),
                        Err(_) => self.avisar(format!(
                            "Estilo de cota {nome}: valor \"{valor}\" do grupo {codigo} não é um \
                             número válido; variável ignorada."
                        )),
                    }
                }
            } else if codigo_de_seta(codigo) {
                match self.nome_do_bloco(self.pares[k].valor) {
                    Some(nome_reg) => ec.definir(codigo, nome_reg),
                    None => self.avisar(format!(
                        "Estilo de cota {nome}: bloco de seta não encontrado; usada a seta cheia."
                    )),
                }
            } else if codigo == 340 {
                // DIMTXSTY: o handle do estilo de texto vira o nome dele.
                match self.nome_do_estilo_texto(self.pares[k].valor) {
                    Some(nome_estilo) => ec.estilo_texto = nome_estilo,
                    None => self.avisar(format!(
                        "Estilo de cota {nome}: estilo de texto não encontrado; usado Standard."
                    )),
                }
            }
        }
        // Arquivo antigo gravado por este programa: o Standard só tinha DIMZIN, DIMDEC e DIMDSEP.
        // Ganha o que o estilo padrão hoje acrescenta (DIMTIH, DIMTOH e DIMTAD), para as cotas
        // novas ficarem como as antigas. O Standard do AutoCAD traz muitas outras variáveis e
        // não é mexido.
        if nome.eq_ignore_ascii_case("Standard")
            && ec.variaveis.len() == 3
            && ec
                .variaveis
                .iter()
                .all(|v| matches!(v.codigo, 78 | 271 | 278))
        {
            ec.definir(73, "0");
            ec.definir(74, "0");
            ec.definir(77, "1");
        }
        match self.doc.estilo_cota_mut(nome) {
            Some(existente) => *existente = ec,
            None => self.doc.estilos_cota.push(ec),
        }
        Ok(())
    }

    fn registro_estilo_texto(
        &mut self,
        nome: &str,
        flags: i32,
        a: usize,
        b: usize,
    ) -> Result<(), ErroDxf> {
        if flags & 1 != 0 {
            return Ok(()); // arquivo de formas (.shx de tipo de linha), não é estilo de texto
        }
        let existia = self.doc.estilo_texto(nome).is_some();
        let mut e = self
            .doc
            .estilo_texto(nome)
            .cloned()
            .unwrap_or_else(|| EstiloTexto::novo(nome));
        e.fonte = String::new();
        for k in a..b {
            match self.pares[k].codigo {
                40 => e.altura = self.numero(k)?,
                41 => e.fator_largura = self.numero(k)?,
                50 => e.inclinacao = self.numero(k)?,
                71 => e.geracao = self.inteiro(k)?,
                42 => e.ultima_altura = self.numero(k)?,
                3 => e.fonte = self.texto(k),
                4 => e.fonte_grande = self.texto(k),
                _ => {}
            }
        }
        if existia {
            if let Some(x) = self
                .doc
                .estilos_texto
                .iter_mut()
                .find(|x| mesmo_nome(&x.nome, nome))
            {
                *x = e;
            }
        } else {
            self.doc.estilos_texto.push(e);
        }
        Ok(())
    }

    fn ler_blocos(&mut self, i: &mut usize) -> Result<(), ErroDxf> {
        while *i < self.n() && !self.eh(*i, 0, "ENDSEC") {
            if !self.eh(*i, 0, "BLOCK") {
                *i += 1;
                continue;
            }
            let b = self.fim_do_grupo(*i + 1);
            let mut nome = String::new();
            let mut descricao = String::new();
            let mut flags = 0;
            let mut base = Vetor3D::default();
            for k in *i + 1..b {
                match self.pares[k].codigo {
                    2 => nome = self.texto(k),
                    4 => descricao = self.texto(k),
                    70 => flags = self.inteiro(k)?,
                    10 => base.x = self.numero(k)?,
                    20 => base.y = self.numero(k)?,
                    30 => base.z = self.numero(k)?,
                    _ => {}
                }
            }
            *i = b;
            let espaco =
                comeca_com_ci(&nome, "*Model_Space") || comeca_com_ci(&nome, "*Paper_Space");
            if espaco
                || flags & (4 | 8 | 16) != 0
                || nome.is_empty()
                || self.blocos_lidos.contains(&nome.to_lowercase())
            {
                if !espaco && !nome.is_empty() {
                    self.avisar(format!(
                        "Bloco {nome} não lido (referência externa ou nome repetido)."
                    ));
                }
                if comeca_com_ci(&nome, "*Paper_Space") {
                    // Bloco de uma folha: as entidades ficam guardadas até ler os LAYOUT.
                    let chave = nome.to_uppercase();
                    self.papel_por_bloco.entry(chave.clone()).or_default();
                    self.ler_entidades(i, &Destino::Papel(chave), "ENDBLK")?;
                } else {
                    self.ler_entidades(i, &Destino::Descarte, "ENDBLK")?;
                }
                continue;
            }
            self.blocos_lidos.insert(nome.to_lowercase());
            self.doc.blocos.push(Bloco {
                anonimo: flags & 1 != 0,
                nome,
                descricao,
                ponto_base: base,
                entidades: Vec::new(),
            });
            let indice = self.doc.blocos.len() - 1;
            self.ler_entidades(i, &Destino::Bloco(indice), "ENDBLK")?;
        }
        *i += 1;
        Ok(())
    }

    fn ler_entidades(
        &mut self,
        i: &mut usize,
        destino: &Destino,
        ate: &str,
    ) -> Result<(), ErroDxf> {
        while *i < self.n() && !self.eh(*i, 0, ate) && !self.eh(*i, 0, "ENDSEC") {
            if self.pares[*i].codigo == 0 {
                self.ler_entidade(i, destino)?;
            } else {
                *i += 1;
            }
        }
        if ate != "ENDSEC" && self.eh(*i, 0, ate) {
            *i = self.fim_do_grupo(*i + 1);
        } else if ate == "ENDSEC" && self.eh(*i, 0, "ENDSEC") {
            *i += 1;
        }
        Ok(())
    }

    fn acrescentar(&mut self, destino: &Destino, e: Entidade2D) {
        match destino {
            Destino::Modelo => self.doc.modelo.push(e),
            Destino::Bloco(k) => self.doc.blocos[*k].entidades.push(e),
            Destino::Papel(chave) => self
                .papel_por_bloco
                .entry(chave.clone())
                .or_default()
                .push(e),
            Destino::Descarte => {}
        }
    }

    fn ler_entidade(&mut self, i: &mut usize, destino: &Destino) -> Result<(), ErroDxf> {
        if !self.recuperar {
            return self.ler_entidade_estrita(i, destino);
        }
        let ini = *i;
        let fim = self.fim_da_entidade(ini);
        let o_que = format!("entidade {}", maiusculas(self.pares[ini].valor));
        if !self.tolerar(&o_que, ini, fim, |l| l.ler_entidade_estrita(i, destino))? {
            *i = fim;
        }
        Ok(())
    }

    fn ler_entidade_estrita(&mut self, i: &mut usize, destino: &Destino) -> Result<(), ErroDxf> {
        let tipo = maiusculas(self.pares[*i].valor);
        let a0 = *i + 1;
        let b0 = self.fim_do_grupo(a0);
        *i = b0;
        let forma = match tipo.as_str() {
            "LINE" => self.ler_linha(a0, b0)?,
            "LWPOLYLINE" => self.ler_polilinha(a0, b0)?,
            "CIRCLE" => self.ler_circulo(a0, b0, false)?,
            "ARC" => self.ler_circulo(a0, b0, true)?,
            "TEXT" => Forma2D::Texto(self.ler_texto(a0, b0, false)?.0),
            "ATTDEF" => {
                let (texto, etiqueta, opcoes, pergunta) = self.ler_texto(a0, b0, true)?;
                Forma2D::DefinicaoAtributo(DefinicaoAtributo {
                    texto,
                    etiqueta,
                    opcoes,
                    pergunta,
                })
            }
            "MTEXT" => self.ler_texto_multilinha(a0, b0)?,
            "HATCH" => self.ler_hachura(a0, b0)?,
            "DIMENSION" => self.ler_cota(a0, b0)?,
            "POINT" => self.ler_ponto(a0, b0)?,
            "SOLID" => self.ler_solido(a0, b0)?,
            "VIEWPORT" => self.ler_janela(a0, b0)?,
            "LEADER" => self.ler_chamada(a0, b0)?,
            "INSERT" => {
                let mut ins = self.ler_insercao(a0, b0)?;
                while self.eh(*i, 0, "ATTRIB") {
                    let a = *i + 1;
                    let b = self.fim_do_grupo(a);
                    *i = b;
                    let (texto, etiqueta, opcoes, _) = self.ler_texto(a, b, true)?;
                    let mut comuns = Propriedades::default();
                    self.comuns(a, b, &mut comuns)?;
                    ins.atributos.push(Atributo {
                        comuns,
                        texto,
                        etiqueta,
                        opcoes,
                    });
                }
                if self.eh(*i, 0, "SEQEND") {
                    *i = self.fim_do_grupo(*i + 1);
                }
                Forma2D::Insercao(ins)
            }
            t if TIPOS_GUARDADOS.contains(&t) => {
                self.conferir_valores_da_guardada(a0, b0)?;
                Forma2D::Guardada {
                    tipo: t.to_owned(),
                    grupos: self.grupos_da_entidade(a0, b0),
                }
            }
            "POLYLINE" => match self.ler_polilinha_antiga(i, a0, b0)? {
                Some(forma) => forma,
                None => {
                    self.ignorar("POLYLINE");
                    return Ok(());
                }
            },
            _ => {
                if tipo != "SEQEND" {
                    self.ignorar(&tipo);
                }
                return Ok(());
            }
        };
        let mut comuns = Propriedades::default();
        let no_papel_esta = self.comuns(a0, b0, &mut comuns)?;
        let e = Entidade2D::com_propriedades(forma, comuns);
        let eh_janela = matches!(e.forma, Forma2D::Janela(_));
        if matches!(e.forma, Forma2D::Chamada(_)) && !self.ultima_anotacao.is_empty() {
            let handle = std::mem::take(&mut self.ultima_anotacao);
            self.chamadas_pendentes.push((e.id, handle));
        }
        let no_bloco_do_papel = matches!(destino, Destino::Papel(_));
        if no_bloco_do_papel || (no_papel_esta && matches!(destino, Destino::Modelo)) {
            // Bloco de uma folha, ou folha aberta (que fica no ENTITIES com 67=1).
            let alvo = if no_bloco_do_papel {
                destino.clone()
            } else {
                Destino::Papel("*PAPER_SPACE".to_owned())
            };
            self.guardar_do_papel(&e, a0, b0);
            self.registrar_handle(&e, a0, b0);
            self.acrescentar(&alvo, e);
        } else if no_papel_esta {
            self.no_papel += 1; // papel dentro de bloco comum
        } else if eh_janela {
            self.ignorar("VIEWPORT fora do papel");
        } else {
            if !matches!(destino, Destino::Descarte) {
                self.registrar_handle(&e, a0, b0);
            }
            self.acrescentar(destino, e);
        }
        Ok(())
    }

    /// Guarda o handle (grupo 5) da entidade que ficou numa lista, para o DIMASSOC.
    fn registrar_handle(&mut self, e: &Entidade2D, a: usize, b: usize) {
        for k in a..b {
            match self.pares[k].codigo {
                5 => {
                    self.entidade_por_handle
                        .insert(maiusculas(self.pares[k].valor), e.id);
                    break;
                }
                100 => break,
                _ => {}
            }
        }
    }

    /// Entidade que ficou numa folha: guarda o handle (para o 340 das janelas) e, se é janela,
    /// os handles que ela aponta, para resolver no fim.
    fn guardar_do_papel(&mut self, e: &Entidade2D, a: usize, b: usize) {
        if let Some(k) = (a..b).find(|&k| self.pares[k].codigo == 5) {
            self.papel_por_handle
                .insert(maiusculas(self.pares[k].valor), e.id);
        }
        if matches!(e.forma, Forma2D::Janela(_))
            && (!self.ultima_congeladas.is_empty() || !self.ultimo_contorno.is_empty())
        {
            self.pendentes.push(JanelaPendente {
                janela: e.id,
                congeladas: self.ultima_congeladas.clone(),
                contorno: self.ultimo_contorno.clone(),
            });
        }
    }

    /// Propriedades comuns da entidade; devolve se ela é do espaço do papel (grupo 67).
    fn comuns(&self, a: usize, b: usize, e: &mut Propriedades) -> Result<bool, ErroDxf> {
        let mut papel = false;
        for k in a..b {
            match self.pares[k].codigo {
                101 => break, // objeto embutido (MTEXT de atributo de várias linhas)
                8 => e.camada = self.texto(k),
                6 => e.tipo_linha = self.texto(k),
                62 => e.cor = self.inteiro(k)?,
                420 => e.cor_rgb = Some((self.inteiro(k)? as u32) & 0xFF_FFFF),
                48 => e.escala_tipo = self.numero(k)?,
                370 => e.espessura = self.inteiro(k)?,
                60 => e.invisivel = self.inteiro(k)? != 0,
                67 => papel = self.inteiro(k)? != 0,
                210 => e.extrusao.x = self.numero(k)?,
                220 => e.extrusao.y = self.numero(k)?,
                230 => e.extrusao.z = self.numero(k)?,
                _ => {}
            }
        }
        if e.tipo_linha.eq_ignore_ascii_case("ByLayer") {
            e.tipo_linha.clear();
        }
        Ok(papel)
    }

    fn ler_linha(&self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut l = Linha::default();
        for k in a..b {
            match self.pares[k].codigo {
                10 => l.inicio.x = self.numero(k)?,
                20 => l.inicio.y = self.numero(k)?,
                30 => l.inicio.z = self.numero(k)?,
                11 => l.fim.x = self.numero(k)?,
                21 => l.fim.y = self.numero(k)?,
                31 => l.fim.z = self.numero(k)?,
                _ => {}
            }
        }
        Ok(Forma2D::Linha(l))
    }

    fn ler_polilinha(&self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut p = Polilinha::default();
        for k in a..b {
            match self.pares[k].codigo {
                70 => p.fechada = self.inteiro(k)? & 1 != 0,
                43 => p.largura_constante = self.numero(k)?,
                38 => p.elevacao = self.numero(k)?,
                10 => p.acrescentar(self.numero(k)?, 0.0, 0.0),
                20 => {
                    if let Some(v) = p.vertices.last_mut() {
                        v.y = self.numero(k)?;
                    }
                }
                40 => {
                    if let Some(v) = p.vertices.last_mut() {
                        v.largura_inicio = self.numero(k)?;
                    }
                }
                41 => {
                    if let Some(v) = p.vertices.last_mut() {
                        v.largura_fim = self.numero(k)?;
                    }
                }
                42 => {
                    if let Some(v) = p.vertices.last_mut() {
                        v.bojo = self.numero(k)?;
                    }
                }
                _ => {}
            }
        }
        Ok(Forma2D::Polilinha(p))
    }

    /// POLYLINE 2D antiga (`POLYLINE`, `VERTEX`..., `SEQEND`) lida como polilinha leve: vértices
    /// com bojo (42) e larguras (40 e 41, ou as padrão da polilinha), fechada pelo bit 1 do
    /// grupo 70 e elevação (30 da polilinha). `i` está no primeiro `VERTEX` e termina depois
    /// do `SEQEND`. Devolve `None` (a polilinha não é lida e fica na lista de avisos) se ela
    /// não é uma polilinha 2D simples: 3D (bit 8), malha poligonal (16, 32) ou de faces (64),
    /// com vértices de ajuste de curva ou de spline (bits 2 e 4, e vértices com os bits 1, 8
    /// ou 16), porque o resultado como polilinha leve seria outro desenho.
    fn ler_polilinha_antiga(
        &self,
        i: &mut usize,
        a: usize,
        b: usize,
    ) -> Result<Option<Forma2D>, ErroDxf> {
        let mut p = Polilinha::default();
        let mut flags = 0;
        let (mut largura_inicio, mut largura_fim) = (0.0, 0.0);
        for k in a..b {
            match self.pares[k].codigo {
                70 => flags = self.inteiro(k)?,
                30 => p.elevacao = self.numero(k)?,
                40 => largura_inicio = self.numero(k)?,
                41 => largura_fim = self.numero(k)?,
                _ => {}
            }
        }
        let mut simples = flags & (2 | 4 | 8 | 16 | 32 | 64) == 0;
        while self.eh(*i, 0, "VERTEX") {
            let fim = self.fim_do_grupo(*i + 1);
            let mut v = VerticePoli {
                largura_inicio,
                largura_fim,
                ..VerticePoli::default()
            };
            for k in *i + 1..fim {
                match self.pares[k].codigo {
                    10 => v.x = self.numero(k)?,
                    20 => v.y = self.numero(k)?,
                    40 => v.largura_inicio = self.numero(k)?,
                    41 => v.largura_fim = self.numero(k)?,
                    42 => v.bojo = self.numero(k)?,
                    70 if self.inteiro(k)? & (1 | 8 | 16 | 32 | 64 | 128) != 0 => simples = false,
                    _ => {}
                }
            }
            p.vertices.push(v);
            *i = fim;
        }
        if self.eh(*i, 0, "SEQEND") {
            *i = self.fim_do_grupo(*i + 1);
        }
        if !simples {
            return Ok(None);
        }
        p.fechada = flags & 1 != 0;
        Ok(Some(Forma2D::Polilinha(p)))
    }

    fn ler_circulo(&self, a: usize, b: usize, arco: bool) -> Result<Forma2D, ErroDxf> {
        let mut c = Arco::default();
        for k in a..b {
            match self.pares[k].codigo {
                10 => c.centro.x = self.numero(k)?,
                20 => c.centro.y = self.numero(k)?,
                30 => c.centro.z = self.numero(k)?,
                40 => c.raio = self.numero(k)?,
                50 if arco => c.angulo_inicio = self.numero(k)?,
                51 if arco => c.angulo_fim = self.numero(k)?,
                _ => {}
            }
        }
        Ok(if arco {
            Forma2D::Arco(c)
        } else {
            Forma2D::Circulo(Circulo {
                centro: c.centro,
                raio: c.raio,
            })
        })
    }

    /// TEXT, ATTDEF ou ATTRIB: o texto e, para o atributo, a etiqueta, as opções e a pergunta.
    fn ler_texto(
        &self,
        a: usize,
        b: usize,
        atributo: bool,
    ) -> Result<(Texto, String, i32, String), ErroDxf> {
        let mut t = Texto::default();
        let mut etiqueta = String::new();
        let mut opcoes = 0;
        let mut pergunta = String::new();
        let mut tem_alinhamento = false;
        for k in a..b {
            match self.pares[k].codigo {
                101 => break,
                10 => t.posicao.x = self.numero(k)?,
                20 => t.posicao.y = self.numero(k)?,
                30 => t.posicao.z = self.numero(k)?,
                11 => {
                    t.ponto_alinhamento.x = self.numero(k)?;
                    tem_alinhamento = true;
                }
                21 => t.ponto_alinhamento.y = self.numero(k)?,
                31 => t.ponto_alinhamento.z = self.numero(k)?,
                40 => t.altura = self.numero(k)?,
                1 => t.valor = self.texto(k),
                50 => t.rotacao = self.numero(k)?,
                41 => t.fator_largura = self.numero(k)?,
                51 => t.inclinacao = self.numero(k)?,
                7 => t.estilo = self.texto(k),
                71 => t.espelho = self.inteiro(k)?,
                72 => t.alinhamento_h = self.inteiro(k)?,
                73 if !atributo => t.alinhamento_v = self.inteiro(k)?,
                74 if atributo => t.alinhamento_v = self.inteiro(k)?,
                2 if atributo => etiqueta = self.texto(k),
                70 if atributo => opcoes = self.inteiro(k)?,
                3 if atributo => pergunta = self.texto(k),
                _ => {}
            }
        }
        if !tem_alinhamento {
            t.ponto_alinhamento = t.posicao;
        }
        Ok((t, etiqueta, opcoes, pergunta))
    }

    fn ler_insercao(&mut self, a: usize, b: usize) -> Result<Insercao, ErroDxf> {
        let mut ins = Insercao::default();
        let mut matriz = false;
        for k in a..b {
            match self.pares[k].codigo {
                2 => ins.nome_bloco = self.texto(k),
                10 => ins.posicao.x = self.numero(k)?,
                20 => ins.posicao.y = self.numero(k)?,
                30 => ins.posicao.z = self.numero(k)?,
                41 => ins.escala.x = self.numero(k)?,
                42 => ins.escala.y = self.numero(k)?,
                43 => ins.escala.z = self.numero(k)?,
                50 => ins.rotacao = self.numero(k)?,
                70 | 71 if self.inteiro(k)? > 1 => matriz = true,
                _ => {}
            }
        }
        if matriz {
            self.avisar("Inserção em matriz (MINSERT) lida só com a primeira cópia.");
        }
        Ok(ins)
    }

    fn ler_texto_multilinha(&self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut t = TextoMultilinha::default();
        let mut bruto: Vec<u8> = Vec::new();
        let (mut dx, mut dy) = (0.0, 0.0);
        let mut tem_direcao = false;
        for k in a..b {
            let codigo = self.pares[k].codigo;
            if codigo == 101 || codigo >= 1000 {
                break;
            }
            match codigo {
                10 => t.posicao.x = self.numero(k)?,
                20 => t.posicao.y = self.numero(k)?,
                30 => t.posicao.z = self.numero(k)?,
                40 => t.altura = self.numero(k)?,
                41 => t.largura_caixa = self.numero(k)?,
                71 => t.anexo = self.inteiro(k)?,
                72 => t.direcao = self.inteiro(k)?,
                // Texto longo vem em pedaços de 250 (grupos 3) e termina no grupo 1. Junta os
                // bytes antes de decodificar: um \U+XXXX pode estar partido.
                3 | 1 => bruto.extend_from_slice(self.pares[k].valor),
                7 => t.estilo = self.texto(k),
                11 => {
                    dx = self.numero(k)?;
                    tem_direcao = true;
                }
                21 => dy = self.numero(k)?,
                50 => t.rotacao = self.numero(k)?,
                73 => t.estilo_espacamento = self.inteiro(k)?,
                44 => t.fator_espacamento = self.numero(k)?,
                _ => {}
            }
        }
        if tem_direcao && (dx != 0.0 || dy != 0.0) {
            t.rotacao = dy.atan2(dx).to_degrees();
        }
        t.valor = self.texto_de(&bruto);
        Ok(Forma2D::TextoMultilinha(t))
    }

    fn ler_ponto(&self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut p = PontoCad::default();
        for k in a..b {
            match self.pares[k].codigo {
                10 => p.posicao.x = self.numero(k)?,
                20 => p.posicao.y = self.numero(k)?,
                30 => p.posicao.z = self.numero(k)?,
                _ => {}
            }
        }
        Ok(Forma2D::Ponto(p))
    }

    fn ler_solido(&self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut s = Solido::default();
        let mut tem4 = false;
        for k in a..b {
            let c = self.pares[k].codigo;
            match c {
                10..=13 => s.cantos[(c - 10) as usize].x = self.numero(k)?,
                20..=23 => s.cantos[(c - 20) as usize].y = self.numero(k)?,
                30..=33 => s.cantos[(c - 30) as usize].z = self.numero(k)?,
                _ => {}
            }
            if c == 13 {
                tem4 = true;
            }
        }
        if !tem4 {
            s.cantos[3] = s.cantos[2];
        }
        Ok(Forma2D::Solido(s))
    }

    /// Grupos de A até B-1 sem handles (5, 102, 330 a 369, 390 a 399, 480 e 481) nem dados
    /// estendidos (1000 em diante): os handles são refeitos na gravação.
    fn grupos_guardados(&self, a: usize, b: usize) -> Vec<GrupoDxf> {
        let mut r = Vec::new();
        let mut k = a;
        while k < b {
            let c = self.pares[k].codigo;
            if c == 102 {
                // Grupo de aplicação: pula até o fecho.
                k += 1;
                while k < b && self.pares[k].codigo != 102 {
                    k += 1;
                }
                k += 1;
                continue;
            }
            if !(c == 5
                || (330..=369).contains(&c)
                || (390..=399).contains(&c)
                || c == 480
                || c == 481
                || c >= 1000)
            {
                // Booleano (290 a 299): lido como booleano, não como texto nem como inteiro
                // qualquer; "1", " 1" e "1.0" são o mesmo valor.
                let valor = if (290..=299).contains(&c) {
                    match val_inteiro_ou_real(self.pares[k].valor) {
                        Some(n) => i32::from(n != 0).to_string(),
                        None => self.texto(k),
                    }
                } else if codigo_inteiro(c) {
                    // Inteiro escrito como real ("70 / 8.0"): guardado como inteiro.
                    normalizar_valor(c, self.pares[k].valor)
                } else {
                    self.texto(k)
                };
                r.push(GrupoDxf { codigo: c, valor });
            }
            k += 1;
        }
        r
    }

    /// Os valores que a entidade guardada leva para o arquivo de volta precisam bater com o
    /// tipo do código (número onde o DXF pede número): a guardada não é interpretada, e um
    /// valor ruim passaria direto para a gravação. No modo estrito é erro; no de recuperação a
    /// entidade é pulada (pelo `tolerar` de quem chama). Inteiro escrito como real é aceito,
    /// como em qualquer outra entidade (ver [`normalizar_valor`]); `grupos_guardados` guarda o
    /// valor já normalizado.
    fn conferir_valores_da_guardada(&self, a: usize, b: usize) -> Result<(), ErroDxf> {
        for p in self.pares.iter().take(b).skip(a) {
            let valor = normalizar_valor(p.codigo, p.valor);
            match valor_valido(p.codigo, &valor) {
                Ok(()) => {}
                Err(MotivoGrupo::NaoInteiro) => {
                    return Err(ErroDxf::InteiroInvalido {
                        linha: p.linha,
                        texto: valor,
                        grupo: p.codigo,
                    });
                }
                Err(_) => {
                    return Err(ErroDxf::NumeroInvalido {
                        linha: p.linha,
                        texto: valor,
                        grupo: p.codigo,
                    });
                }
            }
        }
        Ok(())
    }

    /// Grupos de uma entidade guardada: o que vem depois do bloco comum (`100 AcDbEntity`), sem
    /// os grupos que já são propriedades comuns. Em DXF antigo, sem marcadores de subclasse, são
    /// todos os grupos que não são comuns.
    fn grupos_da_entidade(&self, a: usize, b: usize) -> Vec<GrupoDxf> {
        let todos = self.grupos_guardados(a, b);
        // Fase 0: antes de qualquer marcador; 1: dentro de AcDbEntity; 2: nas subclasses.
        let mut fase = 0;
        let mut r = Vec::new();
        for g in todos {
            if g.codigo == 100 {
                if fase <= 1 && g.valor.eq_ignore_ascii_case("AcDbEntity") {
                    fase = 1;
                    continue;
                }
                fase = 2;
            }
            match fase {
                1 => {}
                0 if grupo_comum(g.codigo) => {}
                _ => r.push(g),
            }
        }
        r
    }

    fn ler_janela(&mut self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut j = Janela::default();
        self.ultima_congeladas.clear();
        self.ultimo_contorno.clear();
        let ini = (a..b)
            .find(|&k| self.eh(k, 100, "AcDbViewport"))
            .map_or(b, |k| k + 1);
        for k in ini..b {
            match self.pares[k].codigo {
                10 => j.centro.x = self.numero(k)?,
                20 => j.centro.y = self.numero(k)?,
                30 => j.centro.z = self.numero(k)?,
                40 => j.largura = self.numero(k)?,
                41 => j.altura = self.numero(k)?,
                68 => j.estado = self.inteiro(k)?,
                69 => j.numero = self.inteiro(k)?,
                12 => j.centro_vista.x = self.numero(k)?,
                22 => j.centro_vista.y = self.numero(k)?,
                16 => j.direcao.x = self.numero(k)?,
                26 => j.direcao.y = self.numero(k)?,
                36 => j.direcao.z = self.numero(k)?,
                17 => j.alvo.x = self.numero(k)?,
                27 => j.alvo.y = self.numero(k)?,
                37 => j.alvo.z = self.numero(k)?,
                45 => j.altura_vista = self.numero(k)?,
                51 => j.giro = self.numero(k)?,
                90 => {
                    // Bandeiras de 32 bits que alguns arquivos escrevem sem sinal (acima de
                    // `i32::MAX`): lidas em 64 bits, só o bit da trava interessa; o valor que
                    // nem número é fica como veio nos grupos guardados e a janela fica livre.
                    let t = para_texto(aparar(self.pares[k].valor));
                    let bandeiras = val_inteiro_ou_real(self.pares[k].valor)
                        .map(i64::from)
                        .or_else(|| t.parse::<i64>().ok())
                        .unwrap_or(0);
                    j.travada = bandeiras & i64::from(super::gravacao::BIT_JANELA_TRAVADA) != 0;
                }
                331 | 341 => self.ultima_congeladas.push(maiusculas(self.pares[k].valor)),
                340 if aparar(self.pares[k].valor) != b"0" => {
                    self.ultimo_contorno = maiusculas(self.pares[k].valor);
                }
                _ => {}
            }
        }
        j.grupos = self.grupos_guardados(ini, b);
        Ok(Forma2D::Janela(j))
    }

    /// LEADER (caso A5): estilo, bandeiras, vértices, ligação à anotação (340, resolvida no fim
    /// da leitura) e os três vetores 211, 212 e 213. A normal (210 a 230) vai na extrusão comum.
    fn ler_chamada(&mut self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut c = Chamada::default();
        self.ultima_anotacao.clear();
        let ini = (a..b)
            .find(|&k| self.eh(k, 100, "AcDbLeader"))
            .map_or(a, |k| k + 1);
        for k in ini..b {
            match self.pares[k].codigo {
                100 if k > ini => break,
                3 => c.estilo = self.texto(k),
                71 => c.seta = self.inteiro(k)? != 0,
                72 => c.caminho = self.inteiro(k)?,
                73 => c.tipo_anotacao = self.inteiro(k)?,
                74 => c.direcao_gancho = self.inteiro(k)?,
                75 => c.com_gancho = self.inteiro(k)? != 0,
                40 => c.altura_anotacao = self.numero(k)?,
                41 => c.largura_anotacao = self.numero(k)?,
                10 => {
                    // Cada 10 abre um vértice; 20 e 30 completam o último.
                    c.vertices.push(Vetor3D::novo(self.numero(k)?, 0.0, 0.0));
                }
                20 => {
                    let y = self.numero(k)?;
                    if let Some(v) = c.vertices.last_mut() {
                        v.y = y;
                    }
                }
                30 => {
                    let z = self.numero(k)?;
                    if let Some(v) = c.vertices.last_mut() {
                        v.z = z;
                    }
                }
                77 => c.cor_da_chamada = self.inteiro(k)?,
                211 => c.direcao_horizontal.x = self.numero(k)?,
                221 => c.direcao_horizontal.y = self.numero(k)?,
                231 => c.direcao_horizontal.z = self.numero(k)?,
                212 => c.deslocamento_do_bloco.x = self.numero(k)?,
                222 => c.deslocamento_do_bloco.y = self.numero(k)?,
                232 => c.deslocamento_do_bloco.z = self.numero(k)?,
                213 => c.deslocamento_da_anotacao.x = self.numero(k)?,
                223 => c.deslocamento_da_anotacao.y = self.numero(k)?,
                233 => c.deslocamento_da_anotacao.z = self.numero(k)?,
                340 if aparar(self.pares[k].valor) != b"0" => {
                    self.ultima_anotacao = maiusculas(self.pares[k].valor);
                }
                _ => {}
            }
        }
        if c.vertices.len() < 2 {
            self.avisar(format!(
                "LEADER com {} vértice(s): o DXF exige pelo menos 2; lida, mas não será gravada.",
                c.vertices.len()
            ));
        }
        Ok(Forma2D::Chamada(c))
    }

    /// Fim da leitura: o 340 de cada chamada vira a entidade da mesma lista (modelo, bloco ou
    /// folha). Anotação de tipo que o programa não lê, ou de outra lista, fica sem ligação, com
    /// aviso.
    fn resolver_chamadas(&mut self) {
        let pendentes = std::mem::take(&mut self.chamadas_pendentes);
        if pendentes.is_empty() {
            return;
        }
        // Em que lista cada entidade está (0 modelo, 1.. blocos e folhas).
        let mut lista_de: HashMap<Id<Entidade2D>, usize> = HashMap::new();
        for (n, lista) in self.doc.listas().enumerate() {
            for e in lista {
                lista_de.insert(e.id, n);
            }
        }
        let mut perdidas = 0;
        for (id, handle) in pendentes {
            let Some(&n) = lista_de.get(&id) else {
                continue;
            };
            let alvo = self
                .entidade_por_handle
                .get(&handle)
                .or_else(|| self.papel_por_handle.get(&handle))
                .copied()
                .filter(|a| *a != id && lista_de.get(a) == Some(&n));
            if alvo.is_none() {
                perdidas += 1;
            }
            if let Some(e) = lista_numero_mut(&mut self.doc, n)
                .iter_mut()
                .find(|e| e.id == id)
                && let Forma2D::Chamada(c) = &mut e.forma
            {
                c.anotacao = alvo;
            }
        }
        if perdidas > 0 {
            self.avisar(format!(
                "{perdidas} chamada(s) (LEADER) ficaram sem a anotação ligada: o texto é de tipo \
                 não lido ou está em outra lista."
            ));
        }
    }

    fn ler_cota(&mut self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut c = Cota::default();
        let mut flags = 0;
        for k in a..b {
            let cod = self.pares[k].codigo;
            if cod >= 1000 {
                break;
            }
            match cod {
                1 => c.texto = self.texto(k),
                2 => c.nome_bloco = self.texto(k),
                3 => c.estilo = self.texto(k),
                40 => c.comprimento_guia = self.numero(k)?,
                42 => c.medida = self.numero(k)?,
                50 => c.rotacao = self.numero(k)?,
                53 => c.rotacao_texto = self.numero(k)?,
                70 => flags = self.inteiro(k)?,
                71 => c.anexo = self.inteiro(k)?,
                10 | 20 | 30 | 11 | 21 | 31 | 13 | 23 | 33 | 14 | 24 | 34 | 15 | 25 | 35 | 16
                | 26 | 36 => {
                    let v = self.numero(k)?;
                    let ponto = match cod % 10 {
                        0 => &mut c.ponto_definicao,
                        1 => &mut c.ponto_texto,
                        3 => &mut c.ponto13,
                        4 => &mut c.ponto14,
                        5 => &mut c.ponto15,
                        _ => &mut c.ponto16,
                    };
                    match cod / 10 - 1 {
                        0 => ponto.x = v,
                        1 => ponto.y = v,
                        _ => ponto.z = v,
                    }
                }
                _ => {}
            }
        }
        self.ler_ajustes_cota(&mut c, a, b)?;
        c.tipo = TipoCota::de_bits(flags);
        c.ordenada_em_x = flags & 64 != 0;
        c.texto_movido = flags & 128 != 0;
        if c.estilo.is_empty() {
            c.estilo = "Standard".to_owned();
        }
        // O grupo 42 do AutoCAD já vem multiplicado pelo DIMLFAC; o programa guarda a medida
        // sem o fator. O ajuste da cota (lido acima) vale mais que o estilo (lido antes das
        // entidades). Só as cotas linear e alinhada, as que o programa recalcula; as outras
        // guardam o 42 como está (e voltam como estão).
        if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) {
            let sem_fator = c.medida / fator_de_escala_linear(&self.doc, &c);
            if sem_fator.is_finite() {
                c.medida = sem_fator;
            } else {
                // Fator minúsculo: a divisão estoura. O 42 fica como veio (o documento tem de
                // continuar gravável e válido no projeto).
                self.avisar(
                    "Fator de escala linear (DIMLFAC) minúsculo demais: a medida da cota ficou como \
                     veio no arquivo, sem a divisão pelo fator.",
                );
            }
        }
        Ok(Forma2D::Cota(c))
    }

    /// Ajustes da cota no XDATA: 1001 ACAD, 1000 DSTYLE, 1002 `{`, pares (1070 código do
    /// DIMSTYLE, valor em 1040, 1070, 1000 ou 1005), 1002 `}`. Os blocos de seta (1005, 341 a
    /// 344) e o estilo de texto (340) são guardados pelo nome. Fica de fora o que não é
    /// guardado no estilo: os códigos novos.
    fn ler_ajustes_cota(&mut self, c: &mut Cota, a: usize, b: usize) -> Result<(), ErroDxf> {
        let mut k = a;
        while k < b && self.pares[k].codigo < 1000 {
            k += 1;
        }
        while k < b
            && !(self.eh(k, 1001, "ACAD")
                && self.eh(k + 1, 1000, "DSTYLE")
                && self.eh(k + 2, 1002, "{"))
        {
            k += 1;
        }
        if k >= b {
            return Ok(());
        }
        k += 3;
        let mut descartou = false;
        while k + 1 < b && self.pares[k].codigo == 1070 {
            let codigo = self.inteiro(k)?;
            let tipo_valor = self.pares[k + 1].codigo;
            if codigo == 340 && tipo_valor == 1005 {
                match self.nome_do_estilo_texto(self.pares[k + 1].valor) {
                    Some(nome) => c.ajustar(codigo, nome),
                    None => descartou = true,
                }
            } else if codigo_de_seta(codigo) && tipo_valor == 1005 {
                match self.nome_do_bloco(self.pares[k + 1].valor) {
                    Some(nome) => c.ajustar(codigo, nome),
                    None => descartou = true,
                }
            } else if !codigo_de_estilo_cota(codigo) {
                descartou = true;
            } else if tipo_valor == 1000 {
                c.ajustar(codigo, self.texto(k + 1));
            } else if tipo_valor == 1040 || tipo_valor == 1070 {
                c.ajustar(codigo, para_texto(aparar(self.pares[k + 1].valor)));
            } else {
                descartou = true;
            }
            k += 2;
        }
        if descartou && !self.avisou_ajuste_cota {
            self.avisou_ajuste_cota = true;
            self.avisar(
                "Ajuste de cota não lido (estilo de texto ou variável sem suporte). O desenho da \
                 cota fica igual, mas, se a cota for recalculada, volta ao valor do estilo.",
            );
        }
        Ok(())
    }

    /// HATCH tem grupos repetidos (10, 20, 40, 72, 73...) com sentido diferente em cada trecho;
    /// por isso é lido em sequência, na ordem da referência do DXF.
    fn ler_hachura(&mut self, a: usize, b: usize) -> Result<Forma2D, ErroDxf> {
        let mut h = Hachura::default();
        let com_ajuste = self.doc.versao_lida.to_uppercase().as_str() >= "AC1024";
        let mut cur = Cursor {
            l: self,
            k: a,
            b,
            orcamento: b - a,
            gasto: 0,
            cortou: false,
        };
        while cur.k < b && !(cur.cod() == 100 && mesmo_texto(cur.l.pares[cur.k].valor, "AcDbHatch"))
        {
            cur.k += 1;
        }
        // Cabeçalho até o número de contornos.
        let mut qtd: i32 = -1;
        while cur.k < b && qtd < 0 {
            match cur.cod() {
                30 => h.elevacao = cur.l.numero(cur.k)?,
                2 => h.nome_padrao = cur.l.texto(cur.k),
                70 => h.solida = cur.l.inteiro(cur.k)? != 0,
                71 => h.associativa = cur.l.inteiro(cur.k)? != 0,
                91 => qtd = cur.l.inteiro(cur.k)?,
                _ => {}
            }
            cur.k += 1;
        }
        let qtd = cur.limitar(qtd);
        for _ in 0..qtd {
            if !cur.gastar() {
                break;
            }
            let k_inicio = cur.k;
            let mut contorno = ContornoHachura {
                flags: cur.int(92)?,
                ..ContornoHachura::default()
            };
            if contorno.flags & 2 != 0 {
                let com_bojo = cur.int(72)? != 0;
                contorno.fechado = cur.int(73)? != 0;
                let nv = cur.int(93)?;
                for _ in 0..cur.limitar(nv) {
                    if !cur.gastar() {
                        break;
                    }
                    let k0 = cur.k;
                    let mut v = VerticePoli {
                        x: cur.num(10)?,
                        y: cur.num(20)?,
                        ..VerticePoli::default()
                    };
                    if com_bojo || cur.cod() == 42 {
                        v.bojo = cur.num(42)?;
                    }
                    if cur.sem_avanco(k0) {
                        break;
                    }
                    contorno.vertices.push(v);
                }
            } else {
                contorno.fechado = true;
                let nb = cur.int(93)?;
                for _ in 0..cur.limitar(nb) {
                    if !cur.gastar() {
                        break;
                    }
                    let k0 = cur.k;
                    let borda = cur.borda(a, com_ajuste)?;
                    if cur.sem_avanco(k0) {
                        break;
                    }
                    contorno.bordas.push(borda);
                }
            }
            // Objetos de origem (associação): só pulados.
            let q = cur.int(97)?;
            let mut j = 0;
            while j < q && cur.cod() == 330 {
                cur.k += 1;
                j += 1;
            }
            if cur.sem_avanco(k_inicio) {
                break;
            }
            h.contornos.push(contorno);
        }
        // Estilo, padrão e sementes.
        while cur.k < b && cur.cod() < 1000 {
            match cur.cod() {
                75 => h.estilo = cur.int(75)?,
                76 => h.tipo_padrao = cur.int(76)?,
                52 => h.angulo = cur.num(52)?,
                41 => h.escala = cur.num(41)?,
                77 => h.dupla = cur.int(77)? != 0,
                78 => {
                    let nl = cur.int(78)?;
                    for _ in 0..cur.limitar(nl) {
                        if !cur.gastar() {
                            break;
                        }
                        let k_linha = cur.k;
                        let mut l = LinhaPadrao {
                            angulo: cur.num(53)?,
                            ..LinhaPadrao::default()
                        };
                        l.base.x = cur.num(43)?;
                        l.base.y = cur.num(44)?;
                        l.deslocamento.x = cur.num(45)?;
                        l.deslocamento.y = cur.num(46)?;
                        let nt = cur.int(79)?;
                        for _ in 0..cur.limitar(nt) {
                            if !cur.gastar() {
                                break;
                            }
                            let k0 = cur.k;
                            let traco = cur.num(49)?;
                            if cur.sem_avanco(k0) {
                                break;
                            }
                            l.tracos.push(traco);
                        }
                        if cur.sem_avanco(k_linha) {
                            break;
                        }
                        h.linhas.push(l);
                    }
                }
                98 => {
                    let ns = cur.int(98)?;
                    for _ in 0..cur.limitar(ns) {
                        if !cur.gastar() {
                            break;
                        }
                        let k0 = cur.k;
                        let semente = cur.pt(10)?;
                        if cur.sem_avanco(k0) {
                            break;
                        }
                        h.sementes.push(semente);
                    }
                }
                _ => cur.k += 1,
            }
        }
        let cortou = cur.cortou;
        if cortou {
            self.avisar(
                "Hachura com contagens maiores do que o arquivo traz: os itens que faltam foram \
                 ignorados.",
            );
        }
        if h.solida {
            h.linhas.clear();
        }
        if h.associativa {
            h.associativa = false;
            if !self.avisou_associativa {
                self.avisar(
                    "Hachura associativa lida sem associação (não acompanha mais o contorno).",
                );
            }
            self.avisou_associativa = true;
        }
        Ok(Forma2D::Hachura(h))
    }

    // -----------------------------------------------------------------------------------
    // OBJECTS: LAYOUT e DIMASSOC
    // -----------------------------------------------------------------------------------

    fn ler_objetos(&mut self, i: &mut usize) -> Result<(), ErroDxf> {
        while *i < self.n() && !self.eh(*i, 0, "ENDSEC") {
            if self.eh(*i, 0, "DIMASSOC") {
                let b = self.fim_do_grupo(*i + 1);
                let a = *i + 1;
                self.tolerar("objeto DIMASSOC", *i, b, |l| l.ler_associacao(a, b))?;
                *i = b;
                continue;
            }
            if self.eh(*i, 0, "XRECORD") {
                // A marca do documento associativo sem DIMASSOC (o gravador a escreve).
                let b = self.fim_do_grupo(*i + 1);
                if (*i + 1..b).any(|k| self.eh(k, 1, MARCA_ASSOCIATIVA)) {
                    self.marca_associativa = true;
                }
                *i = b;
                continue;
            }
            if !self.eh(*i, 0, "LAYOUT") {
                *i += 1;
                continue;
            }
            let b = self.fim_do_grupo(*i + 1);
            let mut l = LayoutLido {
                nome: String::new(),
                ordem: 0,
                handle_bloco: String::new(),
                grupos: Vec::new(),
            };
            let mut ini = b;
            let mut na_layout = false;
            for k in *i + 1..b {
                if self.eh(k, 100, "AcDbPlotSettings") && ini == b {
                    ini = k;
                }
                if self.eh(k, 100, "AcDbLayout") {
                    na_layout = true;
                } else if na_layout {
                    match self.pares[k].codigo {
                        1 => l.nome = self.texto(k),
                        71 => l.ordem = self.inteiro(k)?,
                        330 => l.handle_bloco = maiusculas(self.pares[k].valor),
                        _ => {}
                    }
                }
            }
            l.grupos = self.grupos_guardados(ini, b);
            self.layouts.push(l);
            *i = b;
        }
        if *i < self.n() {
            *i += 1;
        }
        Ok(())
    }

    /// Objeto DIMASSOC: depois do 100 AcDbDimAssoc vêm o 330 da cota, 90 (bits das pontas), 70
    /// e 71; cada ponta começa no 1 AcDbOsnapPointRef. Ponta com mais de uma entidade (331
    /// repetido), com 332, 74, 301 ou 302 (interseção, subentidade de bloco) ou de outra classe
    /// fica marcada como não tratada: a leitura avisa e deixa a ponta solta.
    fn ler_associacao(&mut self, a: usize, b: usize) -> Result<(), ErroDxf> {
        let mut r = AssociacaoLida::default();
        let mut na_classe = false;
        let mut p: i32 = -1;
        for k in a..b {
            if !na_classe {
                if self.eh(k, 100, "AcDbDimAssoc") {
                    na_classe = true;
                }
                continue;
            }
            let codigo = self.pares[k].codigo;
            if codigo == 1 {
                p += 1;
                if p <= 3 {
                    let ponta = &mut r.pontas[p as usize];
                    ponta.tratada = mesmo_texto(self.pares[k].valor, "AcDbOsnapPointRef");
                    ponta.ligacao.subentidade = 2;
                }
                continue;
            }
            if p < 0 {
                match codigo {
                    330 if r.handle_cota.is_empty() => {
                        r.handle_cota = maiusculas(self.pares[k].valor)
                    }
                    90 => r.bits = self.inteiro(k)? & 15,
                    70 => r.espaco = self.inteiro(k)?,
                    71 => r.rotacao = self.inteiro(k)?,
                    _ => {}
                }
                continue;
            }
            if p > 3 {
                continue;
            }
            let ponta = &mut r.pontas[p as usize];
            match codigo {
                72 => ponta.ligacao.osnap = self.inteiro(k)?,
                331 => {
                    if ponta.handle.is_empty() {
                        ponta.handle = maiusculas(self.pares[k].valor);
                    } else {
                        ponta.tratada = false;
                    }
                }
                73 => ponta.ligacao.subentidade = self.inteiro(k)?,
                91 => ponta.ligacao.marcador = self.inteiro(k)?,
                40 => ponta.ligacao.parametro = self.numero(k)?,
                10 => ponta.ligacao.ponto.x = self.numero(k)?,
                20 => ponta.ligacao.ponto.y = self.numero(k)?,
                30 => ponta.ligacao.ponto.z = self.numero(k)?,
                75 => ponta.ligacao.ultimo = self.inteiro(k)?,
                332 | 74 | 301 | 302 => ponta.tratada = false,
                _ => {}
            }
        }
        if !na_classe || r.handle_cota.is_empty() {
            return Ok(());
        }
        let bits: Vec<usize> = (0..4).filter(|bit| r.bits & (1 << bit) != 0).collect();
        if bits.len() as i32 != p + 1 {
            // Bits e pontas não batem: todas as pontas ficam soltas (e avisadas).
            for ponta in &mut r.pontas {
                ponta.tratada = false;
            }
        } else {
            // A ponta lida Q vai para a posição do Q-ésimo bit ligado (bits[Q] >= Q).
            for q in (0..bits.len()).rev() {
                if bits[q] != q {
                    r.pontas[bits[q]] = std::mem::take(&mut r.pontas[q]);
                }
            }
        }
        self.associacoes.push(r);
        Ok(())
    }

    /// `$CLAYER` -> [`Documento2D::camada_atual`]: o nome da tabela, se a camada existe e não está
    /// congelada; a `0` (e a que não existe) fica como `None`, o padrão.
    fn resolver_camada_atual(&mut self) {
        let Some(nome) = self.clayer.take() else {
            return;
        };
        if let Some(c) = self.doc.camada(&nome)
            && !c.nome.eq_ignore_ascii_case("0")
            && !c.congelada
        {
            self.doc.camada_atual = Some(c.nome.clone());
        }
    }

    /// Fim da leitura: liga as pontas das cotas às entidades. Só vale a ligação entre entidades
    /// da mesma lista (modelo ou a mesma folha). Entidade dentro de bloco, de outro espaço, de
    /// tipo não lido ou referência não tratada: a ponta fica solta e o documento avisa uma vez.
    fn resolver_associacoes(&mut self) {
        if self.marca_associativa {
            self.doc.tem_associacao = true;
        }
        if self.associacoes.is_empty() {
            return;
        }
        self.doc.tem_associacao = true;
        let mut vivas: HashMap<Id<Entidade2D>, (ListaRef, usize)> = HashMap::new();
        for (j, e) in self.doc.modelo.iter().enumerate() {
            vivas.insert(e.id, (ListaRef::Modelo, j));
        }
        for (f, folha) in self.doc.folhas.iter().enumerate() {
            for (j, e) in folha.entidades.iter().enumerate() {
                vivas.insert(e.id, (ListaRef::Folha(f), j));
            }
        }
        let mut soltas = 0;
        let associacoes = std::mem::take(&mut self.associacoes);
        for assoc in &associacoes {
            // Cota dentro de bloco (ou não lida): fora do escopo, fica sem ligação.
            let Some(id_cota) = self.entidade_por_handle.get(&assoc.handle_cota).copied() else {
                continue;
            };
            let Some(&(lista_cota, pos_cota)) = vivas.get(&id_cota) else {
                continue;
            };
            let eh_cota = matches!(
                entidade_em(&self.doc, lista_cota, pos_cota).map(|e| &e.forma),
                Some(Forma2D::Cota(_))
            );
            if !eh_cota {
                continue;
            }
            let mut ligacoes: [Option<LigacaoCota>; 4] = [None; 4];
            for (j, ponta) in assoc.pontas.iter().enumerate() {
                if assoc.bits & (1 << j) == 0 {
                    continue;
                }
                let alvo = self
                    .entidade_por_handle
                    .get(&ponta.handle)
                    .and_then(|id| vivas.get(id).map(|v| (*id, *v)))
                    .filter(|(_, (lista_alvo, pos_alvo))| {
                        *lista_alvo == lista_cota
                            && !matches!(
                                entidade_em(&self.doc, *lista_alvo, *pos_alvo).map(|e| &e.forma),
                                Some(Forma2D::Cota(_))
                            )
                    });
                match alvo {
                    Some((id_alvo, _)) if ponta.tratada => {
                        let mut l = ponta.ligacao;
                        l.entidade = Some(id_alvo);
                        ligacoes[j] = Some(l);
                    }
                    _ => soltas += 1,
                }
            }
            if let Some(e) = entidade_em_mut(&mut self.doc, lista_cota, pos_cota)
                && let Forma2D::Cota(c) = &mut e.forma
            {
                c.ligacao_espaco = assoc.espaco;
                c.ligacao_rotacao = assoc.rotacao;
                for (j, l) in ligacoes.iter().enumerate() {
                    if let Some(l) = l {
                        c.ligacoes[j] = *l;
                    }
                }
            }
        }
        if soltas > 0 {
            self.avisar(format!(
                "{soltas} ponta(s) de cota associativa ficaram soltas: a entidade está dentro de \
                 bloco, em outro espaço, é de tipo não lido ou a referência não é tratada nesta versão."
            ));
        }
    }

    /// Fim da leitura: camadas congeladas por janela viram nomes e o 340 vira a entidade da
    /// mesma folha. Contorno de tipo não tratado (ou não lido) fica de fora: recorte pelo
    /// retângulo.
    fn resolver_janelas(&mut self) {
        let pendentes = std::mem::take(&mut self.pendentes);
        for p in &pendentes {
            let Some((f, pos)) = self.doc.folhas.iter().enumerate().find_map(|(f, folha)| {
                folha
                    .entidades
                    .iter()
                    .position(|e| e.id == p.janela)
                    .map(|j| (f, j))
            }) else {
                continue;
            };
            let mut nomes = Vec::new();
            for h in &p.congeladas {
                if let Some(nome) = self.camada_por_handle.get(h) {
                    nomes.push(nome.clone());
                }
            }
            let achou_contorno = if p.contorno.is_empty() {
                None
            } else {
                self.papel_por_handle
                    .get(&p.contorno)
                    .copied()
                    .filter(|id| self.doc.folhas[f].entidades.iter().any(|e| e.id == *id))
            };
            let valido =
                achou_contorno.is_some_and(|id| contorno_valido(&self.doc.folhas[f].entidades, id));
            if let Forma2D::Janela(j) = &mut self.doc.folhas[f].entidades[pos].forma {
                for nome in nomes {
                    if !j.congela_camada(&nome) {
                        j.camadas_congeladas.push(nome);
                    }
                }
                if !p.contorno.is_empty() {
                    j.contorno = if valido { achou_contorno } else { None };
                }
            }
            if !p.contorno.is_empty() && !valido && !self.avisou_recorte {
                if achou_contorno.is_some() {
                    self.avisar(
                        "Janela do papel recortada por um contorno que não é polilinha nem círculo: \
                         lida como retângulo, sem o recorte.",
                    );
                } else {
                    self.avisar(
                        "Janela do papel recortada por um contorno que não foi encontrado nesta folha \
                         (ou é de outra folha): lida como retângulo, sem o recorte.",
                    );
                }
                self.avisou_recorte = true;
            }
        }
    }

    /// Cria as folhas pelos LAYOUT lidos, na ordem das abas, com as entidades do bloco de cada
    /// uma. Entidades do papel sem LAYOUT (arquivo antigo ou feito à mão) vão para uma folha
    /// com o nome do bloco, e o documento avisa.
    fn montar_folhas(&mut self) {
        let mut layouts = std::mem::take(&mut self.layouts);
        layouts.sort_by_key(|l| l.ordem); // estável, como a inserção do original
        let mut ativa: Option<usize> = None;
        for l in layouts {
            let nome_bloco = match self.nome_do_bloco(l.handle_bloco.as_bytes()) {
                Some(n) if !n.is_empty() => n,
                _ => {
                    self.avisar(format!(
                        "Folha (LAYOUT) \"{}\" sem bloco do papel achado no arquivo: não lida.",
                        l.nome
                    ));
                    continue;
                }
            };
            if comeca_com_ci(&nome_bloco, "*Model_Space") {
                continue;
            }
            let mut f = Folha::nova(l.nome);
            f.ordem = l.ordem;
            f.grupos = l.grupos;
            let chave = nome_bloco.to_uppercase();
            if let Some(entidades) = self.papel_por_bloco.remove(&chave) {
                f.entidades = entidades;
            }
            self.doc.folhas.push(f);
            if chave == "*PAPER_SPACE" {
                ativa = Some(self.doc.folhas.len() - 1);
            }
        }
        let mut chaves: Vec<String> = self.papel_por_bloco.keys().cloned().collect();
        chaves.sort();
        for chave in chaves {
            let Some(entidades) = self.papel_por_bloco.remove(&chave) else {
                continue;
            };
            if entidades.is_empty() {
                continue;
            }
            let mut f = if chave == "*PAPER_SPACE" {
                Folha::nova("Layout1")
            } else {
                Folha::nova(format!("Folha {chave}"))
            };
            f.entidades = entidades;
            f.ordem = self.doc.folhas.len() as i32 + 1;
            let nome = f.nome.clone();
            self.doc.folhas.push(f);
            if chave == "*PAPER_SPACE" {
                ativa = Some(self.doc.folhas.len() - 1);
            }
            self.avisar(format!(
                "Entidades do espaço do papel sem folha (LAYOUT) no arquivo: ficaram na folha {nome}."
            ));
        }
        self.doc.folha_ativa = match ativa {
            Some(a) => Some(a),
            None if !self.doc.folhas.is_empty() => Some(0),
            None => None,
        };
    }
}

/// Grupos que são propriedades comuns da entidade (já lidos em [`Propriedades`]).
fn grupo_comum(codigo: i32) -> bool {
    matches!(codigo, 8 | 6 | 62 | 420 | 48 | 370 | 60 | 67)
}

fn entidade_em(doc: &Documento2D, lista: ListaRef, pos: usize) -> Option<&Entidade2D> {
    match lista {
        ListaRef::Modelo => doc.modelo.get(pos),
        ListaRef::Folha(f) => doc.folhas.get(f).and_then(|folha| folha.entidades.get(pos)),
    }
}

fn entidade_em_mut(doc: &mut Documento2D, lista: ListaRef, pos: usize) -> Option<&mut Entidade2D> {
    match lista {
        ListaRef::Modelo => doc.modelo.get_mut(pos),
        ListaRef::Folha(f) => doc
            .folhas
            .get_mut(f)
            .and_then(|folha| folha.entidades.get_mut(pos)),
    }
}

/// Posição de leitura sequencial dentro de uma entidade (para a HATCH).
///
/// Cada laço de itens (contornos, vértices, bordas, nós, controles, linhas de padrão, traços e
/// sementes) gasta do `orcamento` (o número de pares da entidade) e para se uma volta não
/// consumiu nenhum par: a memória fica proporcional ao tamanho do arquivo, nunca ao quadrado
/// dele (uma contagem grande com itens vazios não multiplica).
struct Cursor<'l, 'a> {
    l: &'l Leitor<'a>,
    k: usize,
    b: usize,
    orcamento: usize,
    gasto: usize,
    /// Algum laço foi interrompido pelo orçamento ou por não avançar.
    cortou: bool,
}

impl Cursor<'_, '_> {
    fn cod(&self) -> i32 {
        if self.k < self.b {
            self.l.pares[self.k].codigo
        } else {
            -1
        }
    }

    /// Limita uma contagem lida do arquivo ao que ainda resta de pares e de orçamento.
    fn limitar(&self, contagem: i32) -> usize {
        usize::try_from(contagem)
            .unwrap_or(0)
            .min(self.b.saturating_sub(self.k))
            .min(self.orcamento - self.gasto)
    }

    /// Gasta uma unidade do orçamento da entidade; `false` se acabou.
    fn gastar(&mut self) -> bool {
        if self.gasto >= self.orcamento {
            self.cortou = true;
            false
        } else {
            self.gasto += 1;
            true
        }
    }

    /// `true` (e marca o corte) se a volta que começou em `k_inicio` não consumiu nenhum par.
    fn sem_avanco(&mut self, k_inicio: usize) -> bool {
        if self.k == k_inicio {
            self.cortou = true;
            true
        } else {
            false
        }
    }

    /// Lê o grupo esperado; se não vier, devolve 0 sem avançar (arquivo incompleto).
    fn num(&mut self, codigo: i32) -> Result<f64, ErroDxf> {
        if self.cod() == codigo {
            let v = self.l.numero(self.k)?;
            self.k += 1;
            Ok(v)
        } else {
            Ok(0.0)
        }
    }

    fn int(&mut self, codigo: i32) -> Result<i32, ErroDxf> {
        if self.cod() == codigo {
            let v = self.l.inteiro(self.k)?;
            self.k += 1;
            Ok(v)
        } else {
            Ok(0)
        }
    }

    fn pt(&mut self, codigo: i32) -> Result<Ponto2D, ErroDxf> {
        let x = self.num(codigo)?;
        let y = self.num(codigo + 10)?;
        Ok(Ponto2D::novo(x, y))
    }

    fn borda(
        &mut self,
        inicio_da_entidade: usize,
        com_ajuste: bool,
    ) -> Result<BordaHachura, ErroDxf> {
        let tipo = self.int(72)?;
        match tipo {
            1 => {
                let inicio = self.pt(10)?;
                let fim = self.pt(11)?;
                Ok(BordaHachura::Linha { inicio, fim })
            }
            2 => {
                let centro = self.pt(10)?;
                let raio = self.num(40)?;
                let angulo_inicio = self.num(50)?;
                let angulo_fim = self.num(51)?;
                let anti_horario = self.int(73)? != 0;
                Ok(BordaHachura::Arco {
                    centro,
                    raio,
                    angulo_inicio,
                    angulo_fim,
                    anti_horario,
                })
            }
            3 => {
                let centro = self.pt(10)?;
                let eixo_maior = self.pt(11)?;
                let razao = self.num(40)?;
                let angulo_inicio = self.num(50)?;
                let angulo_fim = self.num(51)?;
                let anti_horario = self.int(73)? != 0;
                Ok(BordaHachura::Elipse {
                    centro,
                    eixo_maior,
                    razao,
                    angulo_inicio,
                    angulo_fim,
                    anti_horario,
                })
            }
            4 => {
                let grau = self.int(94)?;
                let racional = self.int(73)? != 0;
                let periodica = self.int(74)? != 0;
                let qn = self.int(95)?;
                let qc = self.int(96)?;
                let n_nos = self.limitar(qn);
                let n_controle = self.limitar(qc);
                let mut nos = Vec::new();
                let mut controle = Vec::new();
                let mut pesos = Vec::new();
                for _ in 0..n_nos {
                    if !self.gastar() {
                        break;
                    }
                    let k0 = self.k;
                    let no = self.num(40)?;
                    if self.sem_avanco(k0) {
                        break;
                    }
                    nos.push(no);
                }
                for _ in 0..n_controle {
                    if !self.gastar() {
                        break;
                    }
                    let k0 = self.k;
                    let ponto = self.pt(10)?;
                    if self.sem_avanco(k0) {
                        break;
                    }
                    controle.push(ponto);
                    if racional {
                        // M14: peso ausente vale 1.0, o neutro (com 0.0 o ponto some da curva).
                        pesos.push(if self.cod() == 42 { self.num(42)? } else { 1.0 });
                    } else if self.cod() == 42 {
                        self.num(42)?;
                    }
                }
                // Dados de ajuste (R2010 em diante): não existem no R2000; descartados.
                if com_ajuste && self.cod() == 97 {
                    let qa = self.int(97)?;
                    for _ in 0..self.limitar(qa) {
                        if !self.gastar() {
                            break;
                        }
                        let k0 = self.k;
                        self.pt(11)?;
                        if self.sem_avanco(k0) {
                            break;
                        }
                    }
                    if self.cod() == 12 {
                        self.pt(12)?;
                    }
                    if self.cod() == 13 {
                        self.pt(13)?;
                    }
                }
                Ok(BordaHachura::Spline {
                    grau,
                    racional,
                    periodica,
                    nos,
                    controle,
                    pesos,
                })
            }
            _ => {
                let referencia = self.k.saturating_sub(1).max(inicio_da_entidade);
                Err(ErroDxf::BordaDeHachuraDesconhecida {
                    linha: self.l.pares.get(referencia).map_or(0, |p| p.linha),
                    tipo,
                })
            }
        }
    }
}
