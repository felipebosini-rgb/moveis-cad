//! O documento do desenho 2D e as operações sobre ele.
//!
//! Os tipos de dados vêm do `modelo` (módulo `desenho2d`, reexportados aqui) para que o
//! `Desenho2D` do projeto use o mesmo tipo sem ciclo de dependência. Este módulo acrescenta a
//! lógica: limites do desenho, texto simples do MTEXT, ligações de cota, o estilo de cota
//! padrão e os **ganchos** que as etapas seguintes preenchem ([`Ganchos`]).

use std::collections::HashMap;

use crate::indice::IndiceEntidades;

pub use modelo::Id;
pub use modelo::{
    Arco, Atributo, Bloco, BordaHachura, COR_POR_BLOCO, COR_POR_CAMADA, Camada, Chamada, Circulo,
    ContornoHachura, Cota, DefinicaoAtributo, Documento2D, ESPESSURA_PADRAO, ESPESSURA_POR_BLOCO,
    ESPESSURA_POR_CAMADA, Entidade2D, EstiloCota, EstiloTexto, Folha, Forma2D, GrupoDxf, Hachura,
    Insercao, Janela, LigacaoCota, Linha, LinhaPadrao, Polilinha, Ponto2D, PontoCad, Propriedades,
    Solido, Texto, TextoMultilinha, TipoCota, TipoLinha, VariavelCota, VerticePoli, Vetor3D,
    mesmo_nome,
};

// ---------------------------------------------------------------------------------------
// Ganchos das etapas seguintes
// ---------------------------------------------------------------------------------------

/// O que um gancho que refaz ou gera o desenho de uma cota devolve: se conseguiu e o que o desenho
/// avisou (por exemplo, a cota que ganhou bloco próprio porque o dela era dividido com outra).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultadoDoGancho {
    pub feito: bool,
    pub avisos: Vec<String>,
}

/// Pontos de extensão que dependem de módulos das etapas seguintes do CAD 2D. Os métodos têm
/// um comportamento padrão da etapa 1 ([`GanchosPadrao`]): nada é redesenhado nem criado. Os
/// ganchos da etapa 2 estão em `cad2d::cotas::GanchosCotas`.
///
/// - **Etapa 2** (`Cad.Cotas` e `Cad.Setas` do programa original): [`redesenhar_cota`],
///   [`gerar_bloco_cota`] e [`garantir_bloco_de_seta`] (feitos em `GanchosCotas`).
/// - **Etapa 3C** (`Cad.Edicao`): [`ligacao_por_posicao`] (feito em `GanchosCotas`, pela regra de
///   `cad2d::edicao::ligacao_da_posicao`).
///
/// [`redesenhar_cota`]: Ganchos::redesenhar_cota
/// [`gerar_bloco_cota`]: Ganchos::gerar_bloco_cota
/// [`garantir_bloco_de_seta`]: Ganchos::garantir_bloco_de_seta
/// [`ligacao_por_posicao`]: Ganchos::ligacao_por_posicao
pub trait Ganchos {
    /// O programa sabe redesenhar o bloco de uma cota que mudou? Padrão da etapa 1: não (a cota
    /// mudada é gravada com o desenho antigo, com aviso).
    fn redesenha_cotas(&self) -> bool {
        false
    }

    /// Refaz o bloco `*D` da cota (`cota` é a entidade, que está no documento). `false` se
    /// não sabe redesenhar o tipo. Chamado para a cota marcada como desatualizada, antes de
    /// gravar.
    fn redesenhar_cota(&self, _documento: &mut Documento2D, _cota: Id<Entidade2D>) -> bool {
        false
    }

    /// Como [`Ganchos::redesenhar_cota`], mas devolvendo também os avisos do redesenho
    /// ([`atualizar_cotas`] os repassa a quem chamou). Padrão: o que `redesenhar_cota` faz, sem
    /// avisos.
    fn redesenhar_cota_avisando(
        &self,
        documento: &mut Documento2D,
        cota: Id<Entidade2D>,
    ) -> ResultadoDoGancho {
        ResultadoDoGancho {
            feito: self.redesenhar_cota(documento, cota),
            avisos: Vec::new(),
        }
    }

    /// Redesenha várias cotas (todas marcadas como desatualizadas), uma depois da outra, na
    /// ordem dada, e devolve o resultado de cada uma (um por `Id`). Dá o mesmo resultado que
    /// chamar [`Ganchos::redesenhar_cota_avisando`] em cada uma; quem implementa pode montar os
    /// índices de busca uma vez para o lote todo (o redesenho de milhares de cotas não fica
    /// quadrático). Chamado por [`atualizar_cotas`]. Padrão: um redesenho por cota.
    fn redesenhar_cotas_avisando(
        &self,
        documento: &mut Documento2D,
        cotas: &[Id<Entidade2D>],
    ) -> Vec<ResultadoDoGancho> {
        cotas
            .iter()
            .map(|&cota| self.redesenhar_cota_avisando(documento, cota))
            .collect()
    }

    /// Gera o bloco `*D` de uma cota que não tem bloco (só a linear e a alinhada, no programa
    /// original), e põe o nome dele na cota. `false` se não consegue: a cota não é gravada.
    fn gerar_bloco_cota(&self, _documento: &mut Documento2D, _cota: Id<Entidade2D>) -> bool {
        false
    }

    /// Como [`Ganchos::gerar_bloco_cota`], mas devolvendo também os avisos do desenho. Padrão: o
    /// que `gerar_bloco_cota` faz, sem avisos.
    fn gerar_bloco_cota_avisando(
        &self,
        documento: &mut Documento2D,
        cota: Id<Entidade2D>,
    ) -> ResultadoDoGancho {
        ResultadoDoGancho {
            feito: self.gerar_bloco_cota(documento, cota),
            avisos: Vec::new(),
        }
    }

    /// Garante que o bloco de seta `nome` existe no documento, criando o bloco padrão do
    /// AutoCAD que falta. `false` se não existe e não sabe criar: a seta cai para a cheia,
    /// com aviso. Padrão da etapa 1: vale o nome vazio (seta cheia) ou um bloco que já existe.
    fn garantir_bloco_de_seta(&self, documento: &mut Documento2D, nome: &str) -> bool {
        nome.is_empty() || documento.bloco(nome).is_some()
    }

    /// O nome do bloco de seta como ele está no documento (o programa original normaliza os
    /// nomes das setas do AutoCAD). Padrão: o próprio nome.
    fn nome_da_seta(&self, nome: &str) -> String {
        nome.to_owned()
    }

    /// Regra por posição (etapa 11 do programa original): para a ponta `ponta` (0 = origem 13,
    /// 1 = origem 14) da cota linear ou alinhada `cota`, que está em `lista`, devolve a
    /// ligação que a regra de edição usa, ou `None` se a ponta não segue nenhuma entidade.
    /// Usado pelo gravador num documento sem associação, para o AutoCAD levar as cotas como o
    /// programa leva. Padrão: nenhuma ligação.
    fn ligacao_por_posicao(
        &self,
        _lista: &[Entidade2D],
        _cota: &Cota,
        _ponta: usize,
    ) -> Option<LigacaoCota> {
        None
    }

    /// [`Ganchos::ligacao_por_posicao`] para **todas** as cotas de `lista` de uma vez: uma entrada
    /// por entidade da lista (`[ponta 0, ponta 1]`; `[None, None]` onde não é cota linear nem
    /// alinhada). É o que o gravador chama (uma vez por lista): quem implementa pode montar os
    /// índices de busca uma vez, e o gravador não fica quadrático no número de cotas. Padrão: chama
    /// [`Ganchos::ligacao_por_posicao`] por cota e por ponta.
    fn ligacoes_por_posicao(&self, lista: &[Entidade2D]) -> Vec<[Option<LigacaoCota>; 2]> {
        lista
            .iter()
            .map(|e| match &e.forma {
                Forma2D::Cota(c) if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) => [
                    self.ligacao_por_posicao(lista, c, 0),
                    self.ligacao_por_posicao(lista, c, 1),
                ],
                _ => [None, None],
            })
            .collect()
    }
}

/// A cota com o `Id` (no modelo, nas folhas ou nos blocos). É uma varredura linear: quem busca
/// muitas cotas usa o [`IndiceEntidades`] (`indice.cota(documento, id)`), montado uma vez.
pub fn cota_por_id(documento: &Documento2D, id: Id<Entidade2D>) -> Option<&Cota> {
    documento
        .listas()
        .flat_map(<[Entidade2D]>::iter)
        .find(|e| e.id == id)
        .and_then(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
}

/// A cota com o `Id`, para mudar (no modelo, nas folhas ou nos blocos). Varredura linear; ver
/// [`cota_por_id`] e [`IndiceEntidades::cota_mut`].
pub fn cota_por_id_mut(documento: &mut Documento2D, id: Id<Entidade2D>) -> Option<&mut Cota> {
    let listas = std::iter::once(&mut documento.modelo)
        .chain(documento.folhas.iter_mut().map(|f| &mut f.entidades))
        .chain(documento.blocos.iter_mut().map(|b| &mut b.entidades));
    for lista in listas {
        if let Some(e) = lista.iter_mut().find(|e| e.id == id)
            && let Forma2D::Cota(c) = &mut e.forma
        {
            return Some(c);
        }
    }
    None
}

/// O que [`atualizar_cotas`] fez.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AtualizacaoDeCotas {
    /// Quantas cotas marcadas como desatualizadas foram redesenhadas.
    pub refeitas: usize,
    /// O que não pôde ser refeito (a cota fica com o desenho antigo), sem repetição.
    pub avisos: Vec<String>,
}

/// Redesenha as cotas marcadas como `desatualizada` (as mudadas pela API de [`CotaExt`]) com os
/// ganchos dados e tira a marca de todas, refeitas ou não. Com os ganchos da etapa 1
/// ([`GanchosPadrao`]) nada é refeito e o aviso diz isso; com os de `cad2d::cotas` as cotas
/// linear e alinhada são refeitas no mesmo bloco `*D`.
pub fn atualizar_cotas(documento: &mut Documento2D, ganchos: &dyn Ganchos) -> AtualizacaoDeCotas {
    // Junta antes de redesenhar: o redesenho muda a lista de blocos.
    let fila: Vec<(Id<Entidade2D>, TipoCota, String)> = documento
        .listas()
        .flat_map(<[Entidade2D]>::iter)
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.desatualizada => Some((e.id, c.tipo, c.nome_bloco.clone())),
            _ => None,
        })
        .collect();
    let mut r = AtualizacaoDeCotas::default();
    let avisar = |r: &mut AtualizacaoDeCotas, texto: String| {
        if !r.avisos.contains(&texto) {
            r.avisos.push(texto);
        }
    };
    if fila.is_empty() {
        return r;
    }
    // Tira a marca de todas (refeitas ou não). O índice é montado uma vez: achar cada cota pelo
    // `Id` numa varredura linear faria o conjunto quadrático (M5 da revisão do PR 32).
    let indice = IndiceEntidades::novo(documento);
    for (id, _, _) in &fila {
        if let Some(c) = indice.cota_mut(documento, *id) {
            c.desatualizada = false;
        }
    }
    let ids: Vec<Id<Entidade2D>> = fila.iter().map(|(id, _, _)| *id).collect();
    let resultados = if ganchos.redesenha_cotas() {
        ganchos.redesenhar_cotas_avisando(documento, &ids)
    } else {
        Vec::new()
    };
    for (k, (_, tipo, bloco)) in fila.iter().enumerate() {
        if !ganchos.redesenha_cotas() {
            avisar(
                &mut r,
                "Cota mudou e não foi redesenhada: o programa está sem a rotina de redesenho \
                 (etapa 2 do CAD 2D); o desenho dela ficou o antigo."
                    .to_owned(),
            );
            continue;
        }
        // Um gancho que devolve menos resultados que cotas (não deveria) conta o resto como
        // não refeito.
        let g = resultados.get(k).cloned().unwrap_or_default();
        for a in g.avisos {
            avisar(&mut r, a);
        }
        if g.feito {
            r.refeitas += 1;
        } else if !matches!(tipo, TipoCota::Linear | TipoCota::Alinhada) {
            avisar(
                &mut r,
                "Cota que não é linear nem alinhada mudou e não foi redesenhada; o desenho \
                 dela ficou o antigo."
                    .to_owned(),
            );
        } else {
            avisar(
                &mut r,
                format!(
                    "Cota linear ou alinhada ({bloco}) mudou, mas o desenho novo não pôde ser \
                     gerado; o desenho dela ficou o antigo."
                ),
            );
        }
    }
    r
}

/// O contorno de recorte de uma janela é válido na lista: a entidade está nela e é uma polilinha
/// ou um círculo (arco não vale).
pub fn contorno_valido(lista: &[Entidade2D], contorno: Id<Entidade2D>) -> bool {
    lista
        .iter()
        .any(|e| e.id == contorno && matches!(e.forma, Forma2D::Polilinha(_) | Forma2D::Circulo(_)))
}

/// Os ganchos da etapa 1: não redesenham nem criam nada.
#[derive(Clone, Copy, Debug, Default)]
pub struct GanchosPadrao;

impl Ganchos for GanchosPadrao {}

// ---------------------------------------------------------------------------------------
// Códigos de estilo de cota
// ---------------------------------------------------------------------------------------

/// Variáveis de estilo de cota que o DXF R2000 aceita e que o programa guarda: números e os
/// textos DIMPOST (3) e DIMAPOST (4). Ficam de fora as referências (340 a 345: estilo de
/// texto e blocos de seta, que vão à parte, pelo nome) e os códigos de versões novas.
pub fn codigo_de_estilo_cota(codigo: i32) -> bool {
    matches!(codigo, 3 | 4 | 40..=48 | 71..=79 | 140..=148 | 170..=179 | 271..=286 | 288 | 289 | 371 | 372)
}

/// Variáveis de estilo de cota que guardam um bloco de seta (341 a 344), pelo nome.
pub fn codigo_de_seta(codigo: i32) -> bool {
    (341..=344).contains(&codigo)
}

/// Grupo do valor de uma variável de cota no XDATA: 1000 texto (DIMPOST, DIMAPOST), 1040
/// número real, 1070 inteiro.
pub fn tipo_xdata_de_cota(codigo: i32) -> i32 {
    match codigo {
        3 | 4 => 1000,
        40..=48 | 140..=148 => 1040,
        _ => 1070,
    }
}

/// Estilo de cota novo do programa (DIMZIN, DIMDEC, DIMDSEP e os valores em mm explícitos).
pub fn estilo_cota_padrao(nome: &str) -> EstiloCota {
    EstiloCota::padrao(nome)
}

/// Fator de escala linear (DIMLFAC, 144) da cota: o do ajuste da cota, senão o do estilo,
/// senão 1; zero ou negativo vale 1. O grupo 42 do AutoCAD já vem multiplicado por ele.
pub fn fator_de_escala_linear(documento: &Documento2D, cota: &Cota) -> f64 {
    let do_ajuste = cota
        .ajuste(144)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite());
    let fator = do_ajuste.unwrap_or_else(|| {
        documento
            .estilo_cota(&cota.estilo)
            .map_or(1.0, |e| e.numero(144, 1.0))
    });
    if fator > 0.0 { fator } else { 1.0 }
}

/// A medida (grupo 42) que a cota leva para o arquivo, e se ficou sem o fator.
///
/// O arquivo do AutoCAD traz o 42 já multiplicado por DIMLFAC; o programa guarda a medida sem
/// o fator. A leitura deixa a medida crua (sem dividir) quando a divisão estoura, e a gravação
/// não pode zerá-la na volta: se o produto não é finito, ou é menor que 1e-12 (que o arquivo
/// escreve como zero) sendo a medida maior que isso, grava a medida como está e devolve
/// `true` (o chamador avisa). Assim a medida lida crua volta crua, e a gravação nunca zera a
/// medida calada.
pub fn medida_no_arquivo(documento: &Documento2D, cota: &Cota) -> (f64, bool) {
    let produto = cota.medida * fator_de_escala_linear(documento, cota);
    let some = produto.abs() < 1e-12 && cota.medida.abs() >= 1e-12;
    if !produto.is_finite() || some {
        (cota.medida, true)
    } else {
        (produto, false)
    }
}

// ---------------------------------------------------------------------------------------
// Operações da cota
// ---------------------------------------------------------------------------------------

/// Operações da [`Cota`] (as do programa original que não são só dados).
pub trait CotaExt {
    /// A ponta `ponta` (0 a 3) está ligada à entidade `alvo`?
    fn ligada_a(&self, ponta: usize, alvo: Id<Entidade2D>) -> bool;
    /// Solta as pontas ligadas a `alvo` (`None` = todas). Devolve quantas soltou.
    fn soltar_de(&mut self, alvo: Option<Id<Entidade2D>>) -> usize;
    /// Muda um ponto da cota pelo grupo do DXF (10, 11, 13, 14, 15 ou 16) e marca o bloco como
    /// desatualizado. Outro grupo, ou ponto com número que não é finito (NaN, infinito): `false` e
    /// nada muda. Ponto igual ao atual: `true`, sem marcar.
    fn mudar_ponto(&mut self, grupo: i32, ponto: Vetor3D) -> bool;
    /// Edições pela API: mudam e marcam o bloco como desatualizado, só se o valor mudou.
    fn mudar_texto(&mut self, texto: &str);
    fn mudar_estilo(&mut self, estilo: &str);
    fn mudar_ajuste(&mut self, codigo: i32, valor: &str);
    fn tirar_ajuste(&mut self, codigo: i32);
    /// Liga ou desliga o texto fora da posição padrão (bit 128) e marca, só se mudou.
    fn mudar_texto_movido(&mut self, valor: bool);
}

impl CotaExt for Cota {
    fn ligada_a(&self, ponta: usize, alvo: Id<Entidade2D>) -> bool {
        self.ligacoes
            .get(ponta)
            .is_some_and(|l| l.entidade == Some(alvo))
    }

    fn soltar_de(&mut self, alvo: Option<Id<Entidade2D>>) -> usize {
        let mut soltas = 0;
        for l in &mut self.ligacoes {
            if l.entidade.is_some() && (alvo.is_none() || l.entidade == alvo) {
                *l = LigacaoCota::default();
                soltas += 1;
            }
        }
        soltas
    }

    fn mudar_ponto(&mut self, grupo: i32, ponto: Vetor3D) -> bool {
        // Ponto com NaN ou infinito é recusado: a cota ficaria sem desenho possível e o documento
        // inteiro deixaria de gravar em DXF.
        if !(ponto.x.is_finite() && ponto.y.is_finite() && ponto.z.is_finite()) {
            return false;
        }
        let atual = match grupo {
            10 => &mut self.ponto_definicao,
            11 => &mut self.ponto_texto,
            13 => &mut self.ponto13,
            14 => &mut self.ponto14,
            15 => &mut self.ponto15,
            16 => &mut self.ponto16,
            _ => return false,
        };
        if *atual != ponto {
            *atual = ponto;
            self.desatualizada = true;
        }
        true
    }

    fn mudar_texto(&mut self, texto: &str) {
        if self.texto != texto {
            self.texto = texto.to_owned();
            self.desatualizada = true;
        }
    }

    fn mudar_estilo(&mut self, estilo: &str) {
        if self.estilo != estilo {
            self.estilo = estilo.to_owned();
            self.desatualizada = true;
        }
    }

    fn mudar_ajuste(&mut self, codigo: i32, valor: &str) {
        if self.ajuste(codigo) != Some(valor) {
            self.ajustar(codigo, valor);
            self.desatualizada = true;
        }
    }

    fn tirar_ajuste(&mut self, codigo: i32) {
        if self.ajuste(codigo).is_some() {
            self.remover_ajuste(codigo);
            self.desatualizada = true;
        }
    }

    fn mudar_texto_movido(&mut self, valor: bool) {
        if self.texto_movido != valor {
            self.texto_movido = valor;
            self.desatualizada = true;
        }
    }
}

/// Solta as pontas das cotas e a anotação das chamadas (LEADER) da lista ligadas a `alvo` (antes
/// de tirar a entidade da lista). Devolve quantas ligações soltou.
pub fn soltar_ligacoes(lista: &mut [Entidade2D], alvo: Id<Entidade2D>) -> usize {
    lista
        .iter_mut()
        .map(|e| match &mut e.forma {
            Forma2D::Cota(c) => c.soltar_de(Some(alvo)),
            Forma2D::Chamada(c) if c.anotacao == Some(alvo) => {
                c.anotacao = None;
                1
            }
            _ => 0,
        })
        .sum()
}

/// A entidade `alvo` serve de anotação da chamada `chamada` (da mesma `lista`)? Ela tem de estar
/// na lista, não ser a própria chamada e não ser uma janela do papel.
pub fn anotacao_valida(
    lista: &[Entidade2D],
    chamada: Id<Entidade2D>,
    alvo: Id<Entidade2D>,
) -> bool {
    alvo != chamada
        && lista
            .iter()
            .any(|x| x.id == alvo && !matches!(x.forma, Forma2D::Janela(_)))
}

// ---------------------------------------------------------------------------------------
// Texto simples do MTEXT
// ---------------------------------------------------------------------------------------

/// Operações do [`TextoMultilinha`].
pub trait TextoMultilinhaExt {
    /// O texto sem os códigos de formato do MTEXT; linhas separadas por `\n`.
    fn texto_simples(&self) -> String;
}

impl TextoMultilinhaExt for TextoMultilinha {
    fn texto_simples(&self) -> String {
        texto_simples(&self.valor)
    }
}

/// Tira os códigos de formato do MTEXT: `\P`, `\N` e `\X` viram quebra de linha, `\~` espaço,
/// `\\`, `\{` e `\}` o próprio caractere, `\L \l \O \o \K \k` somem, `\H \F \C...;` somem com
/// o argumento até o `;`, `\Sa^b;` vira `a/b`, as chaves somem, `%%d`, `%%p` e `%%c` viram
/// `°`, `±` e `Ø`.
pub fn texto_simples(valor: &str) -> String {
    let r: Vec<char> = valor.chars().collect();
    let mut saida = String::with_capacity(valor.len());
    let mut i = 0;
    while i < r.len() {
        let c = r[i];
        if c == '\\' && i + 1 < r.len() {
            let codigo = r[i + 1];
            i += 2;
            match codigo {
                'P' | 'N' | 'X' => saida.push('\n'),
                '~' => saida.push(' '),
                '\\' | '{' | '}' => saida.push(codigo),
                'L' | 'l' | 'O' | 'o' | 'K' | 'k' => {}
                'A' | 'C' | 'c' | 'F' | 'f' | 'H' | 'h' | 'Q' | 'q' | 'T' | 't' | 'W' | 'w'
                | 'p' => {
                    while i < r.len() && r[i] != ';' {
                        i += 1;
                    }
                    i += 1;
                }
                'S' => {
                    // Fração empilhada: \Sa^b; \Sa/b; \Sa#b; vira a/b.
                    let mut pilha = String::new();
                    while i < r.len() && r[i] != ';' {
                        pilha.push(if r[i] == '^' || r[i] == '#' {
                            '/'
                        } else {
                            r[i]
                        });
                        i += 1;
                    }
                    i += 1;
                    saida.push_str(pilha.trim());
                }
                outro => {
                    saida.push('\\');
                    saida.push(outro);
                }
            }
            continue;
        }
        if c == '{' || c == '}' {
            i += 1;
            continue;
        }
        if c == '%' && i + 2 < r.len() && r[i + 1] == '%' {
            let especial = match r[i + 2].to_ascii_uppercase() {
                'D' => Some('°'),
                'P' => Some('±'),
                'C' => Some('Ø'),
                '%' => Some('%'),
                _ => None,
            };
            if let Some(e) = especial {
                saida.push(e);
                i += 3;
                continue;
            }
        }
        saida.push(c);
        i += 1;
    }
    saida
}

/// As linhas de um texto como o `TStringList.Text` do Pascal: separadas por `\n`, `\r` ou
/// `\r\n`, sem uma linha vazia a mais depois do último separador.
fn linhas_do_texto(texto: &str) -> Vec<&str> {
    let mut linhas = Vec::new();
    let bytes = texto.as_bytes();
    let mut inicio = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            linhas.push(&texto[inicio..i]);
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            inicio = i + 1;
        }
        i += 1;
    }
    if inicio < bytes.len() {
        linhas.push(&texto[inicio..]);
    }
    linhas
}

// ---------------------------------------------------------------------------------------
// Limites do desenho
// ---------------------------------------------------------------------------------------

/// Retângulo envolvente (canto mínimo e máximo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa {
    pub min: Vetor3D,
    pub max: Vetor3D,
}

/// Soma um ponto finito à caixa (cria a caixa no primeiro ponto).
fn somar(caixa: &mut Option<Caixa>, p: Vetor3D) {
    // Ponto que estourou (escala enorme sobre coordenada enorme) não entra: a caixa tem de
    // continuar finita.
    if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
        return;
    }
    match caixa {
        None => *caixa = Some(Caixa { min: p, max: p }),
        Some(c) => {
            c.min = Vetor3D::novo(c.min.x.min(p.x), c.min.y.min(p.y), c.min.z.min(p.z));
            c.max = Vetor3D::novo(c.max.x.max(p.x), c.max.y.max(p.y), c.max.z.max(p.z));
        }
    }
}

fn envolver_polilinha(
    vertices: &[VerticePoli],
    fechada: bool,
    elevacao: f64,
    caixa: &mut Option<Caixa>,
) {
    for (i, a) in vertices.iter().enumerate() {
        somar(caixa, Vetor3D::novo(a.x, a.y, elevacao));
        // Arco: soma também o ponto mais afastado da corda (aproximação suficiente).
        if a.bojo != 0.0 {
            let j = i + 1;
            let b = if j < vertices.len() {
                vertices[j]
            } else if fechada {
                vertices[0]
            } else {
                continue;
            };
            let corda = (b.x - a.x).hypot(b.y - a.y);
            if corda == 0.0 {
                continue;
            }
            let flecha = a.bojo * corda / 2.0;
            somar(
                caixa,
                Vetor3D::novo(
                    (a.x + b.x) / 2.0 + flecha * (b.y - a.y) / corda,
                    (a.y + b.y) / 2.0 - flecha * (b.x - a.x) / corda,
                    elevacao,
                ),
            );
        }
    }
}

fn envolver_texto(t: &Texto, caixa: &mut Option<Caixa>) {
    // Largura estimada: 0,8 da altura por caractere.
    let largura = 0.8 * t.altura * t.fator_largura * t.valor.chars().count() as f64;
    let (s, c) = t.rotacao.to_radians().sin_cos();
    somar(caixa, t.posicao);
    somar(
        caixa,
        Vetor3D::novo(
            t.posicao.x + largura * c - t.altura * s,
            t.posicao.y + largura * s + t.altura * c,
            t.posicao.z,
        ),
    );
}

fn envolver_texto_multilinha(t: &TextoMultilinha, caixa: &mut Option<Caixa>) {
    let simples = t.texto_simples();
    let linhas = linhas_do_texto(&simples);
    let maior = linhas.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let largura = if t.largura_caixa > 0.0 {
        t.largura_caixa
    } else {
        0.8 * t.altura * maior as f64
    };
    // Espaçamento entre linhas do AutoCAD: cerca de 5/3 da altura.
    let altura_total =
        t.altura * (1.0 + (linhas.len().max(1) as f64 - 1.0) * 5.0 / 3.0 * t.fator_espacamento);
    let k = t.anexo.clamp(1, 9) as usize - 1;
    let x0 = -((k % 3) as f64) * largura / 2.0;
    let y_topo = (k / 3) as f64 * altura_total / 2.0;
    let (s, c) = t.rotacao.to_radians().sin_cos();
    for q in 0..4 {
        let px = if q == 0 || q == 3 { x0 } else { x0 + largura };
        let py = if q == 0 || q == 1 {
            y_topo - altura_total
        } else {
            y_topo
        };
        somar(
            caixa,
            Vetor3D::novo(
                t.posicao.x + px * c - py * s,
                t.posicao.y + px * s + py * c,
                t.posicao.z,
            ),
        );
    }
}

fn envolver_hachura(h: &Hachura, caixa: &mut Option<Caixa>) {
    let mut ponto = |x: f64, y: f64| somar(caixa, Vetor3D::novo(x, y, h.elevacao));
    for contorno in &h.contornos {
        if contorno.e_polilinha() {
            let mut local = None;
            envolver_polilinha(&contorno.vertices, contorno.fechado, h.elevacao, &mut local);
            if let Some(l) = local {
                ponto(l.min.x, l.min.y);
                ponto(l.max.x, l.max.y);
                // Os outros dois cantos não mudam a caixa.
            }
            continue;
        }
        for borda in &contorno.bordas {
            match borda {
                BordaHachura::Linha { inicio, fim } => {
                    ponto(inicio.x, inicio.y);
                    ponto(fim.x, fim.y);
                }
                BordaHachura::Arco { centro, raio, .. } => {
                    ponto(centro.x - raio, centro.y - raio);
                    ponto(centro.x + raio, centro.y + raio);
                }
                BordaHachura::Elipse {
                    centro, eixo_maior, ..
                } => {
                    let r = eixo_maior.x.hypot(eixo_maior.y);
                    ponto(centro.x - r, centro.y - r);
                    ponto(centro.x + r, centro.y + r);
                }
                BordaHachura::Spline { controle, .. } => {
                    for q in controle {
                        ponto(q.x, q.y);
                    }
                }
            }
        }
    }
}

/// Retângulo envolvente de uma lista de entidades, sem expandir os blocos inseridos (cada
/// inserção conta só pelo ponto de inserção). `None` se a lista não tem nada para medir.
pub fn envolver_lista(entidades: &[Entidade2D]) -> Option<Caixa> {
    let mut caixa: Option<Caixa> = None;
    for e in entidades {
        if let Some(c) = envolver_entidade(e) {
            somar(&mut caixa, c.min);
            somar(&mut caixa, c.max);
        }
    }
    caixa
}

/// Caixa `[xmin, ymin, xmax, ymax]` do trecho varrido de um arco, em mm. Os ângulos são graus, no
/// sentido anti-horário, do início ao fim; fim menor que o início passa por 360. Mede as duas pontas e
/// os quadrantes (0, 90, 180 e 270 graus) que caem no trecho. Só os eletrodutos (`AX-ELETRODUTO`)
/// usam esta medida; os outros arcos seguem medidos como o círculo inteiro.
pub fn caixa_do_arco(a: &Arco) -> [f64; 4] {
    let inicio = a.angulo_inicio;
    let fim = if a.angulo_fim < inicio {
        a.angulo_fim + 360.0
    } else {
        a.angulo_fim
    };
    let varrido = fim - inicio;
    let mut angulos = vec![inicio, fim];
    for quadrante in [0.0, 90.0, 180.0, 270.0] {
        if (quadrante - inicio).rem_euclid(360.0) <= varrido {
            angulos.push(quadrante);
        }
    }
    let mut caixa = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for graus in angulos {
        let (sen, cos) = graus.to_radians().sin_cos();
        let (x, y) = (a.centro.x + a.raio * cos, a.centro.y + a.raio * sen);
        caixa = [
            caixa[0].min(x),
            caixa[1].min(y),
            caixa[2].max(x),
            caixa[3].max(y),
        ];
    }
    caixa
}

/// Retângulo envolvente (aproximado) de uma entidade, sem os blocos que ela insere. A
/// inserção só dá a posição; o documento mede o bloco em [`limites`].
pub fn envolver_entidade(entidade: &Entidade2D) -> Option<Caixa> {
    let mut caixa = None;
    let c = &mut caixa;
    match &entidade.forma {
        Forma2D::Linha(l) => {
            somar(c, l.inicio);
            somar(c, l.fim);
        }
        Forma2D::Polilinha(p) => envolver_polilinha(&p.vertices, p.fechada, p.elevacao, c),
        Forma2D::Circulo(o) => {
            somar(
                c,
                Vetor3D::novo(o.centro.x - o.raio, o.centro.y - o.raio, o.centro.z),
            );
            somar(
                c,
                Vetor3D::novo(o.centro.x + o.raio, o.centro.y + o.raio, o.centro.z),
            );
        }
        Forma2D::Arco(o) if entidade.comuns.camada == crate::vistas::camadas::ELETRODUTO => {
            let [x0, y0, x1, y1] = caixa_do_arco(o);
            somar(c, Vetor3D::novo(x0, y0, o.centro.z));
            somar(c, Vetor3D::novo(x1, y1, o.centro.z));
        }
        Forma2D::Arco(o) => {
            somar(
                c,
                Vetor3D::novo(o.centro.x - o.raio, o.centro.y - o.raio, o.centro.z),
            );
            somar(
                c,
                Vetor3D::novo(o.centro.x + o.raio, o.centro.y + o.raio, o.centro.z),
            );
        }
        Forma2D::Texto(t) => envolver_texto(t, c),
        Forma2D::DefinicaoAtributo(d) => envolver_texto(&d.texto, c),
        Forma2D::Insercao(i) => somar(c, i.posicao),
        Forma2D::TextoMultilinha(t) => envolver_texto_multilinha(t, c),
        Forma2D::Hachura(h) => envolver_hachura(h, c),
        Forma2D::Ponto(p) => somar(c, p.posicao),
        Forma2D::Solido(s) => {
            for canto in s.cantos {
                somar(c, canto);
            }
        }
        Forma2D::Cota(k) => {
            // Sem o bloco, só os pontos que existem para o tipo.
            somar(c, k.ponto_texto);
            match k.tipo {
                TipoCota::Linear | TipoCota::Alinhada => {
                    somar(c, k.ponto_definicao);
                    somar(c, k.ponto13);
                    somar(c, k.ponto14);
                }
                TipoCota::Diametro | TipoCota::Raio => {
                    somar(c, k.ponto_definicao);
                    somar(c, k.ponto15);
                }
                TipoCota::Angular2Linhas | TipoCota::Angular3Pontos => {
                    somar(c, k.ponto_definicao);
                    somar(c, k.ponto13);
                    somar(c, k.ponto14);
                    somar(c, k.ponto15);
                }
                TipoCota::Ordenada => {
                    somar(c, k.ponto13);
                    somar(c, k.ponto14);
                }
            }
        }
        Forma2D::Janela(j) => {
            somar(
                c,
                Vetor3D::novo(
                    j.centro.x - j.largura / 2.0,
                    j.centro.y - j.altura / 2.0,
                    j.centro.z,
                ),
            );
            somar(
                c,
                Vetor3D::novo(
                    j.centro.x + j.largura / 2.0,
                    j.centro.y + j.altura / 2.0,
                    j.centro.z,
                ),
            );
        }
        Forma2D::Chamada(k) => {
            for v in &k.vertices {
                somar(c, *v);
            }
        }
        Forma2D::Guardada { .. } => {}
    }
    caixa
}

/// Os blocos que o bloco `b` referencia (inserções e blocos de cota), pela posição em
/// `documento.blocos` do primeiro bloco de cada nome.
fn referencias_do_bloco<'a>(
    documento: &'a Documento2D,
    indice: &'a HashMap<String, usize>,
    b: usize,
    a_partir_de: usize,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    documento.blocos[b]
        .entidades
        .iter()
        .enumerate()
        .skip(a_partir_de)
        .filter_map(move |(p, e)| {
            let nome = match &e.forma {
                Forma2D::Insercao(i) => &i.nome_bloco,
                Forma2D::Cota(c) => &c.nome_bloco,
                _ => return None,
            };
            indice.get(&nome.to_lowercase()).map(|&c| (p, c))
        })
}

fn indice_de_blocos(documento: &Documento2D) -> HashMap<String, usize> {
    let mut indice = HashMap::new();
    for (i, b) in documento.blocos.iter().enumerate() {
        indice.entry(b.nome.to_lowercase()).or_insert(i);
    }
    indice
}

/// Caixa local de cada bloco (no quadro do próprio bloco, sem o ponto base), calculada uma
/// vez por bloco, e a marca dos que fazem parte de uma referência circular. A busca em
/// profundidade é iterativa (sem estouro de pilha com cadeia longa) e a aresta que volta para
/// um bloco ainda em andamento é ignorada: o custo é O(blocos + entidades), nunca exponencial.
struct Medidas {
    indice: HashMap<String, usize>,
    caixas: Vec<Option<Caixa>>,
    /// 0 = não visitado, 1 = em andamento, 2 = pronto.
    estado: Vec<u8>,
    em_ciclo: Vec<bool>,
}

impl Medidas {
    fn calcular(documento: &Documento2D) -> Self {
        let n = documento.blocos.len();
        let mut m = Medidas {
            indice: indice_de_blocos(documento),
            caixas: vec![None; n],
            estado: vec![0; n],
            em_ciclo: vec![false; n],
        };
        for raiz in 0..n {
            if m.estado[raiz] != 0 {
                continue;
            }
            m.estado[raiz] = 1;
            // Pilha de (bloco, posição da próxima entidade a olhar).
            let mut pilha: Vec<(usize, usize)> = vec![(raiz, 0)];
            while let Some(&(b, pos)) = pilha.last() {
                let proxima = referencias_do_bloco(documento, &m.indice, b, pos).next();
                match proxima {
                    Some((p, c)) => {
                        pilha.last_mut().expect("pilha").1 = p + 1;
                        match m.estado[c] {
                            0 => {
                                m.estado[c] = 1;
                                pilha.push((c, 0));
                            }
                            1 => {
                                // Volta para um bloco em andamento: ciclo (todos os blocos da
                                // pilha de `c` até o topo fazem parte dele).
                                if let Some(base) = pilha.iter().position(|&(x, _)| x == c) {
                                    for &(x, _) in &pilha[base..] {
                                        m.em_ciclo[x] = true;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    None => {
                        let mut caixa = None;
                        m.somar_entidades(
                            documento,
                            &documento.blocos[b].entidades,
                            &Quadro::identidade(),
                            &mut caixa,
                        );
                        m.caixas[b] = caixa;
                        m.estado[b] = 2;
                        pilha.pop();
                    }
                }
            }
        }
        m
    }

    /// Caixa (no quadro local do bloco) do bloco `nome`, se já está pronto. Bloco ainda em
    /// andamento (referência circular) não conta.
    fn do_bloco(&self, nome: &str) -> Option<(usize, Option<Caixa>)> {
        let &i = self.indice.get(&nome.to_lowercase())?;
        (self.estado[i] == 2).then(|| (i, self.caixas[i]))
    }

    /// Soma à `caixa` a caixa de cada entidade, levada para fora pela escala, giro e posição.
    fn somar_entidades(
        &self,
        documento: &Documento2D,
        entidades: &[Entidade2D],
        quadro: &Quadro,
        caixa: &mut Option<Caixa>,
    ) {
        for e in entidades {
            let mut local: Option<Caixa> = None;
            match &e.forma {
                Forma2D::Cota(cota) if self.do_bloco(&cota.nome_bloco).is_some() => {
                    // O bloco da cota já está nas coordenadas do desenho.
                    if let Some((i, Some(c))) = self.do_bloco(&cota.nome_bloco) {
                        let pb = documento.blocos[i].ponto_base;
                        let dele = Quadro {
                            base: pb,
                            posicao: pb,
                            ..Quadro::identidade()
                        };
                        levar(&c, &dele, &mut local);
                    }
                    if local.is_none() {
                        local = envolver_entidade(e);
                    }
                }
                Forma2D::Insercao(i) => {
                    if let Some((idx, Some(c))) = self.do_bloco(&i.nome_bloco) {
                        let pb = documento.blocos[idx].ponto_base;
                        let dele = Quadro {
                            base: pb,
                            posicao: i.posicao,
                            escala: i.escala,
                            rotacao: i.rotacao,
                        };
                        levar(&c, &dele, &mut local);
                    }
                    for a in &i.atributos {
                        envolver_texto(&a.texto, &mut local);
                    }
                    if local.is_none() {
                        somar(&mut local, i.posicao);
                    }
                }
                _ => local = envolver_entidade(e),
            }
            if let Some(local) = local {
                levar(&local, quadro, caixa);
            }
        }
    }
}

/// Como levar o que está num quadro local (o de um bloco) para fora: ponto base do bloco,
/// posição, escala e giro da inserção.
#[derive(Clone, Copy)]
struct Quadro {
    base: Vetor3D,
    posicao: Vetor3D,
    escala: Vetor3D,
    rotacao: f64,
}

impl Quadro {
    fn identidade() -> Self {
        Quadro {
            base: Vetor3D::default(),
            posicao: Vetor3D::default(),
            escala: Vetor3D::novo(1.0, 1.0, 1.0),
            rotacao: 0.0,
        }
    }
}

/// Leva os 4 cantos de um retângulo local para fora (escala, giro, posição) e soma à `caixa`.
fn levar(local: &Caixa, quadro: &Quadro, caixa: &mut Option<Caixa>) {
    let Quadro {
        base,
        posicao,
        escala,
        rotacao,
    } = *quadro;
    let (s, c) = rotacao.to_radians().sin_cos();
    for k in 0..4 {
        let x = if k == 0 || k == 3 {
            local.min.x
        } else {
            local.max.x
        };
        let y = if k == 0 || k == 1 {
            local.min.y
        } else {
            local.max.y
        };
        let px = (x - base.x) * escala.x;
        let py = (y - base.y) * escala.y;
        somar(
            caixa,
            Vetor3D::novo(
                posicao.x + px * c - py * s,
                posicao.y + px * s + py * c,
                posicao.z + local.min.z,
            ),
        );
    }
}

/// Retângulo envolvente do modelo, com os blocos inseridos. `None` se está vazio.
///
/// A caixa de cada bloco é calculada uma vez só (custo proporcional ao tamanho do documento,
/// mesmo com blocos em cadeia ou que se inserem a si mesmos; a referência circular é cortada,
/// veja [`blocos_com_referencia_circular`]). Para inserção girada num ângulo que não é múltiplo
/// de 90 graus a caixa é a do retângulo do bloco inteiro girado, maior do que a das entidades
/// do bloco giradas uma a uma. A diferença **cresce com o aninhamento**: cada nível de bloco
/// girado reenquadra a caixa do nível de dentro, e a 45 graus o lado cresce até raiz de 2
/// vezes por nível (uma linha de 10 em blocos aninhados, cada inserção a 45 graus: a caixa
/// tem 10 de lado com 2 níveis, 20 com 4 e 80 com 8, quando o valor exato dos 8 níveis é a
/// própria linha de 10). A caixa nunca é menor que a exata, então não corta nada; só a vista
/// inicial, `$EXTMIN`/`$EXTMAX` e a janela 1 criada com folga de 10% ficam folgadas demais.
/// Sem giro, ou em múltiplos de 90 graus, o resultado é exato.
pub fn limites(documento: &Documento2D) -> Option<Caixa> {
    let medidas = Medidas::calcular(documento);
    let mut caixa = None;
    medidas.somar_entidades(
        documento,
        &documento.modelo,
        &Quadro::identidade(),
        &mut caixa,
    );
    caixa
}

/// Nomes dos blocos que se referenciam a si mesmos, direta ou indiretamente (por inserção ou
/// por bloco de cota), na ordem de `documento.blocos`. O AutoCAD recusa esse arquivo na
/// auditoria; aqui a medida corta o ciclo.
pub fn blocos_com_referencia_circular(documento: &Documento2D) -> Vec<String> {
    let medidas = Medidas::calcular(documento);
    documento
        .blocos
        .iter()
        .zip(&medidas.em_ciclo)
        .filter(|&(_, &c)| c)
        .map(|(b, _)| b.nome.clone())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn linhas_do_texto_como_o_pascal() {
        assert_eq!(linhas_do_texto(""), Vec::<&str>::new());
        assert_eq!(linhas_do_texto("a\nb\n"), vec!["a", "b"]);
        assert_eq!(linhas_do_texto("a\r\n\r\nb"), vec!["a", "", "b"]);
        assert_eq!(linhas_do_texto("\n"), vec![""]);
    }

    #[test]
    fn dimlfac_zero_ou_negativo_vale_um() {
        let mut doc = Documento2D::novo();
        let mut cota = Cota::default();
        assert_eq!(fator_de_escala_linear(&doc, &cota), 1.0);
        doc.estilo_cota_mut("Standard").unwrap().definir(144, "-2");
        assert_eq!(fator_de_escala_linear(&doc, &cota), 1.0);
        doc.estilo_cota_mut("Standard").unwrap().definir(144, "2");
        assert_eq!(fator_de_escala_linear(&doc, &cota), 2.0);
        cota.ajustar(144, "0.5");
        assert_eq!(fator_de_escala_linear(&doc, &cota), 0.5);
        cota.ajustar(144, "0");
        assert_eq!(fator_de_escala_linear(&doc, &cota), 1.0);
    }
}

#[cfg(test)]
mod testes_do_arco_nos_limites {
    use crate::vistas::camadas;
    use modelo::{Arco, Documento2D, Entidade2D, Forma2D, Id, Propriedades, Uuid, Vetor3D};

    use super::limites;

    /// Um documento com um arco de 0 a 90 graus, raio 1000, centro na origem, na camada dada.
    fn com_arco(camada: &str) -> Documento2D {
        let mut doc = Documento2D::novo();
        doc.modelo.push(Entidade2D {
            id: Id::de_uuid(Uuid::from_u128(1)),
            comuns: Propriedades {
                camada: camada.to_owned(),
                ..Propriedades::default()
            },
            forma: Forma2D::Arco(Arco {
                centro: Vetor3D::novo(0.0, 0.0, 0.0),
                raio: 1000.0,
                angulo_inicio: 0.0,
                angulo_fim: 90.0,
            }),
        });
        doc
    }

    /// O arco do eletroduto mede só o quarto de círculo (0 a 1000 nos dois eixos); o do giro de porta
    /// mede o círculo inteiro, como antes (centro menos e mais o raio).
    #[test]
    fn arco_do_eletroduto_mede_o_trecho_e_o_do_giro_o_circulo() {
        let e = limites(&com_arco(camadas::ELETRODUTO)).expect("caixa do eletroduto");
        assert!(
            e.min.x.abs() < 1e-6 && e.min.y.abs() < 1e-6,
            "mínimo do eletroduto: {} {}",
            e.min.x,
            e.min.y
        );
        assert!(
            (e.max.x - 1000.0).abs() < 1e-6 && (e.max.y - 1000.0).abs() < 1e-6,
            "máximo do eletroduto: {} {}",
            e.max.x,
            e.max.y
        );
        let g = limites(&com_arco(camadas::GIRO)).expect("caixa do giro");
        assert!(
            (g.min.x + 1000.0).abs() < 1e-6 && (g.min.y + 1000.0).abs() < 1e-6,
            "mínimo do giro: {} {}",
            g.min.x,
            g.min.y
        );
        assert!(
            (g.max.x - 1000.0).abs() < 1e-6 && (g.max.y - 1000.0).abs() < 1e-6,
            "máximo do giro: {} {}",
            g.max.x,
            g.max.y
        );
    }
}
