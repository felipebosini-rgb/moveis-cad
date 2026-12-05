//! Auditoria e conserto do documento: procura referências que não fecham (entidade numa camada
//! que não existe, inserção de bloco que não existe, tipo de linha, estilo de texto ou de cota
//! que não existe, ligação de cota, anotação de chamada ou contorno de janela apontando para uma
//! entidade que não está na lista) e, se pedido, conserta.
//!
//! - [`auditar`] só olha: não muda nada no documento.
//! - [`consertar`] muda o documento **no lugar**. Para ser um passo só do desfazer, quem chama
//!   o aplica dentro de uma transação do projeto (`Projeto::transacao` e
//!   `Tx::alterar` sobre o `Desenho2D`): o registro da transação leva o "antes" e o "depois" do
//!   documento, e um único desfazer devolve o documento idêntico ao anterior.
//!
//! | Problema | Conserto |
//! |---|---|
//! | entidade (ou atributo) em camada que não existe, ou com nome vazio | cria a camada (nome vazio: camada `0`) |
//! | inserção de bloco que não existe | remove a inserção (e solta as cotas ligadas a ela) |
//! | tipo de linha (da entidade, do atributo) que não existe | passa a ser "por camada" |
//! | tipo de linha da camada que não existe | `Continuous` (criado se faltar) |
//! | estilo de texto que não existe (texto, MTEXT, atributo, estilo de cota, ajuste 340 da cota) | `Standard` (criado se faltar) |
//! | estilo de cota que não existe | `Standard` (criado se faltar) |
//! | ligação de cota, anotação de chamada (LEADER) ou contorno de janela para entidade que não está na lista (a chamada ligada a si mesma ou a uma janela também) | solta a ligação |
//!
//! Itens examinados: as entidades de todas as listas (modelo, blocos e folhas), as camadas e os
//! estilos de cota.

use std::collections::HashSet;

use crate::documento::{
    Camada, Documento2D, Entidade2D, EstiloCota, EstiloTexto, Forma2D, Id, LigacaoCota, TipoLinha,
    anotacao_valida, contorno_valido, soltar_ligacoes,
};

/// O tipo do problema achado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TipoProblema {
    CamadaInexistente,
    BlocoInexistente,
    TipoLinhaInexistente,
    EstiloTextoInexistente,
    EstiloCotaInexistente,
    LigacaoInvalida,
}

/// Um problema achado.
#[derive(Clone, Debug, PartialEq)]
pub struct Problema {
    pub tipo: TipoProblema,
    /// Onde: `modelo`, `bloco X`, `folha X` ou `tabela de camadas` etc.
    pub onde: String,
    /// A entidade com o problema (`None` nos problemas de tabela).
    pub entidade: Option<Id<Entidade2D>>,
    /// O que está errado, em português.
    pub descricao: String,
}

/// O relatório de [`auditar`] e de [`consertar`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelatorioAuditoria {
    /// Quantos itens foram examinados (entidades, camadas e estilos de cota).
    pub examinados: usize,
    /// Quantos erros foram achados antes de qualquer conserto.
    pub erros: usize,
    /// Quantos foram consertados (sempre 0 em [`auditar`]).
    pub consertos: usize,
    /// Quantos continuam depois do conserto (em [`auditar`], todos os erros).
    pub restantes: usize,
    /// Os problemas achados (antes do conserto).
    pub lista: Vec<Problema>,
}

#[derive(Clone, Copy, Debug)]
enum Lista {
    Modelo,
    Bloco(usize),
    Folha(usize),
}

/// Um problema com o endereço dele no documento, para consertar.
struct Achado {
    problema: Problema,
    lista: Option<Lista>,
    indice: usize,
    /// Atributo da inserção (`Some(k)`), em vez da entidade em si.
    atributo: Option<usize>,
    /// O nome que falta (camada, tipo, estilo) ou o código do ajuste.
    nome: String,
    /// Ponta da cota solta.
    ponta: Option<usize>,
    acao: Acao,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Acao {
    CriarCamada,
    CamadaZero,
    RemoverEntidade,
    TipoPorCamada,
    TipoDaCamadaContinuo,
    EstiloTextoStandard,
    EstiloTextoDoEstiloDeCota,
    AjusteDeEstiloDaCota,
    EstiloCotaStandard,
    SoltarPonta,
    SoltarContorno,
    SoltarAnotacao,
}

/// Nomes (minúsculas) das tabelas do documento.
struct Nomes {
    camadas: HashSet<String>,
    tipos: HashSet<String>,
    estilos_texto: HashSet<String>,
    estilos_cota: HashSet<String>,
    blocos: HashSet<String>,
}

impl Nomes {
    fn de(d: &Documento2D) -> Self {
        let colher = |it: &mut dyn Iterator<Item = &str>| -> HashSet<String> {
            it.map(str::to_lowercase).collect()
        };
        Nomes {
            camadas: colher(&mut d.camadas.iter().map(|c| c.nome.as_str())),
            tipos: colher(&mut d.tipos_linha.iter().map(|c| c.nome.as_str())),
            estilos_texto: colher(&mut d.estilos_texto.iter().map(|c| c.nome.as_str())),
            estilos_cota: colher(&mut d.estilos_cota.iter().map(|c| c.nome.as_str())),
            blocos: colher(&mut d.blocos.iter().map(|c| c.nome.as_str())),
        }
    }
}

fn tem(conjunto: &HashSet<String>, nome: &str) -> bool {
    conjunto.contains(&nome.to_lowercase())
}

fn lista_de(d: &Documento2D, l: Lista) -> &[Entidade2D] {
    match l {
        Lista::Modelo => &d.modelo,
        Lista::Bloco(k) => &d.blocos[k].entidades,
        Lista::Folha(k) => &d.folhas[k].entidades,
    }
}

fn lista_mut(d: &mut Documento2D, l: Lista) -> &mut Vec<Entidade2D> {
    match l {
        Lista::Modelo => &mut d.modelo,
        Lista::Bloco(k) => &mut d.blocos[k].entidades,
        Lista::Folha(k) => &mut d.folhas[k].entidades,
    }
}

fn nome_da_lista(d: &Documento2D, l: Lista) -> String {
    match l {
        Lista::Modelo => "modelo".to_owned(),
        Lista::Bloco(k) => format!("bloco {}", d.blocos[k].nome),
        Lista::Folha(k) => format!("folha {}", d.folhas[k].nome),
    }
}

/// Examina o documento e devolve o relatório. **Não muda nada.**
pub fn auditar(documento: &Documento2D) -> RelatorioAuditoria {
    let (examinados, achados) = examinar(documento);
    let erros = achados.len();
    RelatorioAuditoria {
        examinados,
        erros,
        consertos: 0,
        restantes: erros,
        lista: achados.into_iter().map(|a| a.problema).collect(),
    }
}

/// Examina o documento e conserta o que achou (ver a tabela do módulo). O relatório diz quantos
/// erros havia, quantos foram consertados e quantos restam (zero, a não ser que apareça um
/// caso que o conserto não prevê). O documento muda no lugar: para um único desfazer, aplique
/// numa transação do projeto.
pub fn consertar(documento: &mut Documento2D) -> RelatorioAuditoria {
    let (examinados, achados) = examinar(documento);
    let erros = achados.len();
    aplicar(documento, &achados);
    let restantes = examinar(documento).1.len();
    RelatorioAuditoria {
        examinados,
        erros,
        consertos: erros.saturating_sub(restantes),
        restantes,
        lista: achados.into_iter().map(|a| a.problema).collect(),
    }
}

// ---------------------------------------------------------------------------------------
// Exame
// ---------------------------------------------------------------------------------------

fn examinar(d: &Documento2D) -> (usize, Vec<Achado>) {
    let nomes = Nomes::de(d);
    let mut achados = Vec::new();
    let mut examinados = 0;

    // Tabelas: tipo de linha da camada e estilo de texto do estilo de cota.
    for (k, c) in d.camadas.iter().enumerate() {
        examinados += 1;
        if !c.tipo_linha.is_empty() && !tem(&nomes.tipos, &c.tipo_linha) {
            achados.push(Achado {
                problema: Problema {
                    tipo: TipoProblema::TipoLinhaInexistente,
                    onde: format!("camada {}", c.nome),
                    entidade: None,
                    descricao: format!(
                        "A camada {} usa o tipo de linha {}, que não existe.",
                        c.nome, c.tipo_linha
                    ),
                },
                lista: None,
                indice: k,
                atributo: None,
                nome: c.tipo_linha.clone(),
                ponta: None,
                acao: Acao::TipoDaCamadaContinuo,
            });
        }
    }
    for (k, e) in d.estilos_cota.iter().enumerate() {
        examinados += 1;
        if !e.estilo_texto.is_empty() && !tem(&nomes.estilos_texto, &e.estilo_texto) {
            achados.push(Achado {
                problema: Problema {
                    tipo: TipoProblema::EstiloTextoInexistente,
                    onde: format!("estilo de cota {}", e.nome),
                    entidade: None,
                    descricao: format!(
                        "O estilo de cota {} usa o estilo de texto {}, que não existe.",
                        e.nome, e.estilo_texto
                    ),
                },
                lista: None,
                indice: k,
                atributo: None,
                nome: e.estilo_texto.clone(),
                ponta: None,
                acao: Acao::EstiloTextoDoEstiloDeCota,
            });
        }
    }

    let mut listas = vec![Lista::Modelo];
    listas.extend((0..d.blocos.len()).map(Lista::Bloco));
    listas.extend((0..d.folhas.len()).map(Lista::Folha));
    for l in listas {
        let lista = lista_de(d, l);
        let onde = nome_da_lista(d, l);
        let ids: HashSet<Id<Entidade2D>> = lista.iter().map(|e| e.id).collect();
        for (k, e) in lista.iter().enumerate() {
            examinados += 1;
            let exame = Exame {
                nomes: &nomes,
                lista: l,
                onde: &onde,
                indice: k,
                id: e.id,
                tipo_dxf: e.nome_dxf(),
                achados: &mut achados,
            };
            examinar_entidade(exame, e, &ids, lista);
        }
    }
    (examinados, achados)
}

/// A entidade em exame e onde largar o que se acha.
struct Exame<'a> {
    nomes: &'a Nomes,
    lista: Lista,
    onde: &'a str,
    indice: usize,
    id: Id<Entidade2D>,
    tipo_dxf: &'a str,
    achados: &'a mut Vec<Achado>,
}

impl Exame<'_> {
    fn achar(
        &mut self,
        tipo: TipoProblema,
        atributo: Option<usize>,
        nome: &str,
        acao: Acao,
        descricao: String,
    ) {
        self.achados.push(Achado {
            problema: Problema {
                tipo,
                onde: self.onde.to_owned(),
                entidade: Some(self.id),
                descricao,
            },
            lista: Some(self.lista),
            indice: self.indice,
            atributo,
            nome: nome.to_owned(),
            ponta: None,
            acao,
        });
    }

    fn achar_ponta(&mut self, ponta: Option<usize>, acao: Acao, descricao: String) {
        self.achar(TipoProblema::LigacaoInvalida, None, "", acao, descricao);
        if let Some(a) = self.achados.last_mut() {
            a.ponta = ponta;
        }
    }

    /// Camada e tipo de linha da entidade (ou do atributo `atributo` da inserção).
    fn comuns(&mut self, p: &crate::documento::Propriedades, atributo: Option<usize>) {
        let alvo = if atributo.is_some() {
            "atributo"
        } else {
            "entidade"
        };
        let (tipo_dxf, onde) = (self.tipo_dxf, self.onde);
        if p.camada.trim().is_empty() {
            self.achar(
                TipoProblema::CamadaInexistente,
                atributo,
                "",
                Acao::CamadaZero,
                format!("{alvo} {tipo_dxf} sem nome de camada ({onde})."),
            );
        } else if !tem(&self.nomes.camadas, &p.camada) {
            self.achar(
                TipoProblema::CamadaInexistente,
                atributo,
                &p.camada,
                Acao::CriarCamada,
                format!(
                    "{alvo} {tipo_dxf} na camada {}, que não existe ({onde}).",
                    p.camada
                ),
            );
        }
        if !p.tipo_linha.is_empty()
            && !p.tipo_linha.eq_ignore_ascii_case("ByBlock")
            && !p.tipo_linha.eq_ignore_ascii_case("ByLayer")
            && !tem(&self.nomes.tipos, &p.tipo_linha)
        {
            self.achar(
                TipoProblema::TipoLinhaInexistente,
                atributo,
                &p.tipo_linha,
                Acao::TipoPorCamada,
                format!(
                    "{alvo} {tipo_dxf} com o tipo de linha {}, que não existe ({onde}).",
                    p.tipo_linha
                ),
            );
        }
    }

    fn estilo_de_texto(&mut self, nome: &str, atributo: Option<usize>) {
        if !tem(&self.nomes.estilos_texto, nome) {
            let (tipo_dxf, onde) = (self.tipo_dxf, self.onde);
            self.achar(
                TipoProblema::EstiloTextoInexistente,
                atributo,
                nome,
                Acao::EstiloTextoStandard,
                format!("{tipo_dxf} com o estilo de texto {nome}, que não existe ({onde})."),
            );
        }
    }
}

fn examinar_entidade(
    mut x: Exame<'_>,
    e: &Entidade2D,
    ids: &HashSet<Id<Entidade2D>>,
    lista: &[Entidade2D],
) {
    let onde = x.onde;
    x.comuns(&e.comuns, None);
    match &e.forma {
        Forma2D::Texto(t) => x.estilo_de_texto(&t.estilo, None),
        Forma2D::DefinicaoAtributo(a) => x.estilo_de_texto(&a.texto.estilo, None),
        Forma2D::TextoMultilinha(t) => x.estilo_de_texto(&t.estilo, None),
        Forma2D::Insercao(i) => {
            if !tem(&x.nomes.blocos, &i.nome_bloco) {
                x.achar(
                    TipoProblema::BlocoInexistente,
                    None,
                    &i.nome_bloco,
                    Acao::RemoverEntidade,
                    format!(
                        "Inserção do bloco {}, que não existe ({onde}).",
                        i.nome_bloco
                    ),
                );
            }
            for (q, a) in i.atributos.iter().enumerate() {
                x.comuns(&a.comuns, Some(q));
                x.estilo_de_texto(&a.texto.estilo, Some(q));
            }
        }
        Forma2D::Cota(c) => {
            if !tem(&x.nomes.estilos_cota, &c.estilo) {
                x.achar(
                    TipoProblema::EstiloCotaInexistente,
                    None,
                    &c.estilo,
                    Acao::EstiloCotaStandard,
                    format!("Cota com o estilo {}, que não existe ({onde}).", c.estilo),
                );
            }
            if let Some(estilo) = c.ajuste(340)
                && !tem(&x.nomes.estilos_texto, estilo)
            {
                x.achar(
                    TipoProblema::EstiloTextoInexistente,
                    None,
                    estilo,
                    Acao::AjusteDeEstiloDaCota,
                    format!(
                        "Cota com o ajuste de estilo de texto {estilo}, que não existe ({onde})."
                    ),
                );
            }
            for (p, lig) in c.ligacoes.iter().enumerate() {
                if let Some(alvo) = lig.entidade
                    && !ids.contains(&alvo)
                {
                    x.achar_ponta(
                        Some(p),
                        Acao::SoltarPonta,
                        format!(
                            "Cota com a ponta {p} ligada a uma entidade que não está na lista \
                             ({onde})."
                        ),
                    );
                }
            }
        }
        Forma2D::Chamada(c) => {
            if let Some(alvo) = c.anotacao
                && !anotacao_valida(lista, x.id, alvo)
            {
                x.achar_ponta(
                    None,
                    Acao::SoltarAnotacao,
                    format!(
                        "Chamada ligada a uma anotação que não está na lista, a si mesma ou a \
                         uma janela ({onde})."
                    ),
                );
            }
        }
        Forma2D::Janela(j) => {
            if let Some(alvo) = j.contorno
                && !contorno_valido(lista, alvo)
            {
                x.achar_ponta(
                    None,
                    Acao::SoltarContorno,
                    format!(
                        "Janela recortada por um contorno que não está na folha ou não é \
                         polilinha nem círculo ({onde})."
                    ),
                );
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------
// Conserto
// ---------------------------------------------------------------------------------------

fn aplicar(d: &mut Documento2D, achados: &[Achado]) {
    let mut remover: Vec<(Lista, usize)> = Vec::new();
    let mut precisa_standard_texto = false;
    let mut precisa_standard_cota = false;
    let mut precisa_continuo = false;

    for a in achados {
        match a.acao {
            Acao::CriarCamada => {
                d.garantir_camada(&a.nome);
            }
            Acao::CamadaZero => {
                d.garantir_camada("0");
                if let Some(c) = comuns_de(d, a) {
                    c.camada = "0".to_owned();
                }
            }
            Acao::RemoverEntidade => {
                if let Some(l) = a.lista {
                    remover.push((l, a.indice));
                }
            }
            Acao::TipoPorCamada => {
                if let Some(c) = comuns_de(d, a) {
                    c.tipo_linha.clear();
                }
            }
            Acao::TipoDaCamadaContinuo => {
                if let Some(c) = d.camadas.get_mut(a.indice) {
                    c.tipo_linha = "Continuous".to_owned();
                    precisa_continuo = true;
                }
            }
            Acao::EstiloTextoStandard => {
                precisa_standard_texto = true;
                if let Some(l) = a.lista
                    && let Some(e) = lista_mut(d, l).get_mut(a.indice)
                {
                    match (&mut e.forma, a.atributo) {
                        (Forma2D::Texto(t), None) => t.estilo = "Standard".to_owned(),
                        (Forma2D::DefinicaoAtributo(x), None) => {
                            x.texto.estilo = "Standard".to_owned();
                        }
                        (Forma2D::TextoMultilinha(t), None) => t.estilo = "Standard".to_owned(),
                        (Forma2D::Insercao(i), Some(q)) => {
                            if let Some(at) = i.atributos.get_mut(q) {
                                at.texto.estilo = "Standard".to_owned();
                            }
                        }
                        _ => {}
                    }
                }
            }
            Acao::EstiloTextoDoEstiloDeCota => {
                precisa_standard_texto = true;
                if let Some(e) = d.estilos_cota.get_mut(a.indice) {
                    e.estilo_texto = "Standard".to_owned();
                }
            }
            Acao::AjusteDeEstiloDaCota => {
                precisa_standard_texto = true;
                if let Some(l) = a.lista
                    && let Some(e) = lista_mut(d, l).get_mut(a.indice)
                    && let Forma2D::Cota(c) = &mut e.forma
                {
                    c.ajustar(340, "Standard");
                }
            }
            Acao::EstiloCotaStandard => {
                precisa_standard_cota = true;
                if let Some(l) = a.lista
                    && let Some(e) = lista_mut(d, l).get_mut(a.indice)
                    && let Forma2D::Cota(c) = &mut e.forma
                {
                    c.estilo = "Standard".to_owned();
                }
            }
            Acao::SoltarPonta => {
                if let Some(l) = a.lista
                    && let Some(e) = lista_mut(d, l).get_mut(a.indice)
                    && let Forma2D::Cota(c) = &mut e.forma
                    && let Some(p) = a.ponta
                {
                    c.ligacoes[p] = LigacaoCota::default();
                }
            }
            Acao::SoltarAnotacao => {
                if let Some(l) = a.lista
                    && let Some(e) = lista_mut(d, l).get_mut(a.indice)
                    && let Forma2D::Chamada(c) = &mut e.forma
                {
                    c.anotacao = None;
                }
            }
            Acao::SoltarContorno => {
                if let Some(l) = a.lista
                    && let Some(e) = lista_mut(d, l).get_mut(a.indice)
                    && let Forma2D::Janela(j) = &mut e.forma
                {
                    j.contorno = None;
                }
            }
        }
    }

    if precisa_continuo && d.tipo_linha("Continuous").is_none() {
        let mut t = TipoLinha::novo("Continuous");
        t.descricao = "Solid line".into();
        d.tipos_linha.insert(0, t);
    }
    if precisa_standard_texto && d.estilo_texto("Standard").is_none() {
        d.estilos_texto.insert(0, EstiloTexto::novo("Standard"));
    }
    if precisa_standard_cota && d.estilo_cota("Standard").is_none() {
        d.estilos_cota.insert(0, EstiloCota::padrao("Standard"));
    }
    if d.camada("0").is_none() && d.camadas.is_empty() {
        d.camadas.push(Camada::nova("0"));
    }

    // Remoções por último, do fim para o começo de cada lista (os índices dos achados valem
    // até aqui). A inserção removida solta as cotas ligadas a ela.
    remover.sort_by_key(|&(_, indice)| std::cmp::Reverse(indice));
    for (l, indice) in remover {
        let lista = lista_mut(d, l);
        if indice < lista.len() {
            let id = lista[indice].id;
            soltar_ligacoes(lista, id);
            lista.remove(indice);
        }
    }
}

/// As propriedades comuns da entidade ou do atributo do achado.
fn comuns_de<'a>(
    d: &'a mut Documento2D,
    a: &Achado,
) -> Option<&'a mut crate::documento::Propriedades> {
    let e = lista_mut(d, a.lista?).get_mut(a.indice)?;
    match (a.atributo, &mut e.forma) {
        (None, _) => Some(&mut e.comuns),
        (Some(q), Forma2D::Insercao(i)) => i.atributos.get_mut(q).map(|x| &mut x.comuns),
        _ => None,
    }
}
