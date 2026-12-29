//! Lista de corte e orçamento em CSV.
//!
//! # Formato
//!
//! - **Cabeçalho**: o título de cada coluna do perfil, na ordem do perfil. Com `cabecalho` desligado,
//!   não sai: a primeira linha é a primeira peça (o importador do fornecedor não aceita cabeçalho).
//! - **Linhas de peça**: uma por grupo de peças iguais quando `agrupar_iguais` (ver abaixo)
//!   ou uma por peça. Depois delas, uma linha por ferragem agregada por ambiente, item e
//!   comprimento nominal (`Tipo de material = Ferragem`, medidas vazias, `Nome` e `Material`
//!   com o comprimento quando há, como "Corrediça telescópica 350", `Quantidade` em
//!   **unidades de compra** do item: `ceil(aplicadas / pecas_por_unidade)`, por exemplo 1 par
//!   para duas corrediças; `Etiquetas` e `Ambiente` com o nome do ambiente).
//! - **Fim de linha**: sempre CRLF ([`FIM_DE_LINHA`]), o padrão de CSV/Excel, inclusive depois
//!   da última linha. O perfil não escolhe o fim de linha (os leitores de planilha aceitam
//!   CRLF; o `resumo.txt` é que usa LF).
//! - **Escape**: campo com separador, aspas, CR ou LF vai entre aspas, com as aspas duplicadas.
//! - **Codificação**: UTF-8, com BOM (`EF BB BF`) ou sem, conforme o perfil. Sem a linha de
//!   títulos não sai BOM, mesmo que o perfil o peça: ele grudaria na primeira célula.
//!
//! # Peças iguais
//!
//! Duas peças são iguais quando coincidem, **sem tolerância** (inteiros em micrômetros): ambiente,
//! material, espessura, medidas finais e de corte, fita (material e desconto) nas quatro bordas,
//! bordas inclinadas (material e comprimento), veio e usinagens. O **móvel** entra na comparação
//! (peças de móveis diferentes nunca se juntam). Nome e número não entram. Nas usinagens vale só a
//! geometria (tipo, face, posição e medidas, em coordenadas de corte), em qualquer ordem: quem pediu
//! o furo (`origem`: ferragem, receita ou manual) não conta, senão duas prateleiras iguais com furos
//! de ferragens diferentes nunca se agrupariam. A linha do grupo traz o nome e o móvel da **primeira
//! peça do grupo** (na ordem de `pecas`), `Quantidade` é o tamanho do grupo e a coluna `Número`
//! lista o número de **todas** as peças, separados por espaço (`A-01-04 A-01-05`). Os grupos saem na
//! ordem da primeira peça de cada um.
//!
//! # Medidas
//!
//! As colunas "de corte" são sempre de corte. `Comprimento` e `Largura` trazem a medida
//! enviada do perfil ([`MedidaEnviada`]). `Espessura` é a da chapa. Casas decimais, separador
//! decimal e unidade (`mm`) são os do perfil.
//!
//! # Material e fita
//!
//! - `Material`: código externo do perfil (`sistema_codigo_externo`) quando o material tem,
//!   senão o nome do catálogo (a verificação `FB007` avisa dessa troca).
//! - Colunas de borda, conforme `fita_como`: `Nome` escreve o nome do catálogo; `Codigo`
//!   escreve o código externo (senão o nome); `Simbolo` escreve `X`. Sem fita, a célula fica
//!   vazia. `C1`/`C2` saem em `ymin`/`ymax` e `L1`/`L2` em `xmin`/`xmax` (ver [`crate::peca`]).
//! - `Veio`, `Tipo de material` e o símbolo da fita são os textos de
//!   [`TextosDaLista`] do perfil. Padrão: `Veio` = `Comprimento`, `Largura` ou vazio
//!   (indiferente); tipo = `Chapa`, `Fita`, `Outro` ou `Ferragem`; símbolo `X`.
//! - Ferragens: só entram na lista do fornecedor se `incluir_ferragens`.
//! - `Observação` sai vazia (reservada).
//!
//! # Primeiro lado
//!
//! Com `primeiro_lado = sentido_do_veio` e a peça de veio na largura, a linha descreve a peça
//! **girada 90 graus**, na mesma face: o primeiro lado escrito é o do sentido do veio. Gira-se (e não
//! troca-se os eixos) para não espelhar a peça: com fita em duas bordas vizinhas e uma só face boa,
//! a troca poria a fita na borda errada. O ponto (x, y) vai para (largura - y, x): comprimento e
//! largura trocam (de corte e finais), C1 passa a ser o L1 antigo, C2 o L2 antigo, L1 o C2 antigo e
//! L2 o C1 antigo. A coluna `Veio` escreve `veio_comprimento`, porque depois da volta o veio corre no
//! comprimento escrito. Peça com veio no comprimento ou indiferente não muda. Só a lista muda: a
//! etiqueta e o DXF continuam com o comprimento e a largura do modelo. O orçamento usa sempre
//! `Comprimento`.
//!
//! # Orçamento
//!
//! O `orcamento.csv` é o contrato com o Marcenaria App (que lê a lista pelo nome das colunas),
//! por isso **não depende do formato do fornecedor**: usa sempre [`colunas_opencutlist`],
//! `;`, UTF-8 com BOM, peças iguais agrupadas, material e fita pelo **nome do catálogo**,
//! `Comprimento` e `Largura` finais, medidas exatas em vírgula decimal (até 3 casas, sem
//! zeros à direita, nunca arredondadas em silêncio) e sem unidade escrita. Sai mesmo que o
//! perfil não ligue a lista. Também ignora `incluir_ferragens` (as ferragens sempre entram) e os
//! [`TextosDaLista`] do perfil (usa os padrões, que o leitor reconhece, como `Ferragem`).
//!
//! Duas colunas no fim, depois das do OpenCutList: `Fita da borda inclinada` (o material de fita
//! de maior comprimento inclinado da peça, pelo nome do catálogo) e `Comprimento da borda
//! inclinada` (esse comprimento, em mm, no formato das medidas). Peça sem borda inclinada as deixa
//! vazias. Se a peça tem fitas inclinadas de dois materiais, a verificação `FB016` avisa qual a
//! que o orçamento conta.

use std::collections::HashMap;

use modelo::{
    Ambiente, Id, LadoDoArremate, Material, Medida, Movel, OrigemUsinagem, Papel, Projeto,
    SOBRA_PADRAO_DO_ARREMATE, TipoMaterial, Usinagem, Veio,
};

use crate::peca::{BordaInclinada, FerragemAgregada, FitaDaBorda, PecaFabricacao};
use crate::perfil::{
    CampoColuna, Codificacao, Coluna, FitaComo, MedidaEnviada, NumeroDoGrupo, Perfil, PrimeiroLado,
    TextosDaLista, arredondar_para_casas, colunas_do_orcamento,
};
use crate::plano_corte::{Orientacao, orientacao_do_veio};

/// Fim de linha dos arquivos CSV.
pub const FIM_DE_LINHA: &str = "\r\n";

const BOM_UTF8: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Como as medidas são escritas.
#[derive(Clone, Copy)]
struct FormatoMedida {
    /// `None` = exata: até 3 casas, sem zeros à direita.
    casas: Option<u8>,
    separador: char,
    unidade: bool,
}

/// Tudo que varia entre a lista do fornecedor e o orçamento.
struct Estilo<'a> {
    colunas: &'a [Coluna],
    separador: char,
    bom: bool,
    agrupar: bool,
    numero_do_grupo: NumeroDoGrupo,
    fita_como: FitaComo,
    medida_enviada: MedidaEnviada,
    formato: FormatoMedida,
    /// Sistema cujo código externo vale; `None` = só nomes do catálogo.
    sistema: Option<&'a str>,
    /// Escrever as linhas de ferragem.
    ferragens: bool,
    /// Textos de veio, tipo de material e símbolo da fita.
    textos: &'a TextosDaLista,
    /// Escrever a linha de títulos.
    cabecalho: bool,
    /// De que lado a peça começa (ver "Primeiro lado" no módulo).
    primeiro_lado: PrimeiroLado,
}

/// Um grupo de peças iguais (ou uma peça sozinha).
pub(crate) struct Grupo<'a> {
    pub primeira: &'a PecaFabricacao,
    pub quantidade: u32,
    /// Número de cada peça do grupo, na ordem das peças.
    pub numeros: Vec<&'a str>,
    /// Os trechos das peças do grupo (posição na receita), em ordem e sem repetir (S6).
    pub trechos: Vec<u8>,
}

type ChaveFita = Option<(Id<Material>, Medida)>;
type ChaveDoGrupo = (
    Id<Movel>,
    Id<Ambiente>,
    Id<Material>,
    Medida,
    [Medida; 4],
    [ChaveFita; 4],
    Vec<BordaInclinada>,
    Veio,
    Vec<Usinagem>,
);

fn chave_do_grupo(p: &PecaFabricacao) -> ChaveDoGrupo {
    let fita = |f: Option<FitaDaBorda>| f.map(|f| (f.material, f.descontada));
    (
        p.movel,
        p.ambiente,
        p.material,
        p.espessura,
        [
            p.comprimento_final,
            p.largura_final,
            p.comprimento_corte,
            p.largura_corte,
        ],
        [
            fita(p.fitas.c1),
            fita(p.fitas.c2),
            fita(p.fitas.l1),
            fita(p.fitas.l2),
        ],
        p.bordas_inclinadas.clone(),
        p.veio,
        usinagens_sem_origem(&p.usinagens),
    )
}

/// As usinagens sem `origem` (quem pediu o furo não muda a peça) e em ordem fixa, para
/// comparar a geometria: tipo, face, posição e medidas.
fn usinagens_sem_origem(usinagens: &[Usinagem]) -> Vec<Usinagem> {
    let mut v: Vec<Usinagem> = usinagens
        .iter()
        .cloned()
        .map(|mut u| {
            match &mut u {
                Usinagem::Furo { origem, .. }
                | Usinagem::Rasgo { origem, .. }
                | Usinagem::Rebaixo { origem, .. }
                | Usinagem::Recorte { origem, .. } => *origem = OrigemUsinagem::Manual,
            }
            u
        })
        .collect();
    v.sort_by_cached_key(|u| format!("{u:?}"));
    v
}

/// Agrupa as peças iguais (ver o módulo), na ordem da primeira peça de cada grupo. Sem
/// `agrupar`, um grupo de uma peça para cada peça.
pub(crate) fn agrupar(pecas: &[PecaFabricacao], agrupar: bool) -> Vec<Grupo<'_>> {
    if !agrupar {
        return pecas
            .iter()
            .map(|primeira| Grupo {
                primeira,
                quantidade: 1,
                numeros: vec![primeira.numero.as_str()],
                trechos: trecho_da_peca(primeira).into_iter().collect(),
            })
            .collect();
    }
    let mut indice: HashMap<ChaveDoGrupo, usize> = HashMap::new();
    let mut grupos: Vec<Grupo<'_>> = Vec::new();
    for p in pecas {
        match indice.entry(chave_do_grupo(p)) {
            std::collections::hash_map::Entry::Occupied(e) => {
                let g = &mut grupos[*e.get()];
                g.quantidade += 1;
                g.numeros.push(p.numero.as_str());
                if let Some(t) = trecho_da_peca(p).filter(|t| !g.trechos.contains(t)) {
                    g.trechos.push(t);
                }
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(grupos.len());
                grupos.push(Grupo {
                    primeira: p,
                    quantidade: 1,
                    numeros: vec![p.numero.as_str()],
                    trechos: trecho_da_peca(p).into_iter().collect(),
                });
            }
        }
    }
    // Os trechos do grupo em ordem (S6b), qualquer que seja a peça que abriu o grupo.
    for g in &mut grupos {
        g.trechos.sort_unstable();
    }
    grupos
}

/// Quantas linhas de dados (sem o cabeçalho) a lista do perfil tem: grupos de peças mais
/// ferragens (só se o perfil inclui ferragens na lista).
pub fn linhas_da_lista(
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
) -> usize {
    let ferragens = if perfil.lista.incluir_ferragens {
        ferragens.len()
    } else {
        0
    };
    agrupar(pecas, perfil.lista.agrupar_iguais).len() + ferragens
}

/// Quantas linhas de dados o orçamento tem (sempre com peças iguais agrupadas).
pub fn linhas_do_orcamento(pecas: &[PecaFabricacao], ferragens: &[FerragemAgregada]) -> usize {
    agrupar(pecas, true).len() + ferragens.len()
}

/// Escreve uma medida com as casas e o separador do formato.
fn formatar_medida(medida: Medida, f: FormatoMedida) -> String {
    let m = match f.casas {
        Some(c) => arredondar_para_casas(medida, c),
        None => medida,
    };
    let um = m.um();
    let abs = um.unsigned_abs();
    let (inteiro, fracao) = (abs / 1000, format!("{:03}", abs % 1000));
    let digitos = match f.casas {
        Some(c) => &fracao[..usize::from(c.min(3))],
        None => fracao.trim_end_matches('0'),
    };
    let mut s = String::new();
    if um < 0 {
        s.push('-');
    }
    s.push_str(&inteiro.to_string());
    if !digitos.is_empty() {
        s.push(f.separador);
        s.push_str(digitos);
    }
    if f.unidade {
        s.push_str(" mm");
    }
    s
}

/// Campo CSV com o escape do separador, aspas e quebras de linha.
fn escapar(campo: &str, separador: char) -> String {
    if campo.contains([separador, '"', '\n', '\r']) {
        format!("\"{}\"", campo.replace('"', "\"\""))
    } else {
        campo.to_owned()
    }
}

fn externo<'a>(material: &'a Material, sistema: Option<&str>) -> Option<&'a str> {
    sistema
        .and_then(|s| material.codigos_externos.get(s))
        .map(String::as_str)
        .filter(|c| !c.trim().is_empty())
}

fn nome_do_material(projeto: &Projeto, id: Id<Material>, estilo: &Estilo<'_>) -> String {
    match projeto.materiais().obter(id) {
        Some(m) => externo(m, estilo.sistema).unwrap_or(&m.nome).to_owned(),
        None => String::new(),
    }
}

fn celula_de_fita(projeto: &Projeto, fita: Option<FitaDaBorda>, estilo: &Estilo<'_>) -> String {
    match fita {
        Some(fita) => texto_da_fita(projeto, fita.material, estilo),
        None => String::new(),
    }
}

/// O texto de uma fita conforme `fita_como`: o símbolo, o nome do catálogo ou o código externo.
fn texto_da_fita(projeto: &Projeto, material: Id<Material>, estilo: &Estilo<'_>) -> String {
    match estilo.fita_como {
        FitaComo::Simbolo => estilo.textos.simbolo_fita.clone(),
        FitaComo::Nome => projeto
            .materiais()
            .obter(material)
            .map(|m| m.nome.clone())
            .unwrap_or_default(),
        FitaComo::Codigo => nome_do_material(projeto, material, estilo),
    }
}

/// A célula da borda inclinada: `<fita> <comprimento>` por material, separadas por ` + `.
fn celula_de_borda_inclinada(
    projeto: &Projeto,
    peca: &PecaFabricacao,
    estilo: &Estilo<'_>,
) -> String {
    peca.bordas_inclinadas
        .iter()
        .map(|b| {
            format!(
                "{} {}",
                texto_da_fita(projeto, b.material, estilo),
                formatar_medida(b.comprimento, estilo.formato)
            )
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn tipo_do_material(projeto: &Projeto, id: Id<Material>, estilo: &Estilo<'_>) -> String {
    let t = estilo.textos;
    match projeto.materiais().obter(id).map(|m| &m.tipo) {
        Some(TipoMaterial::Fita { .. }) => t.tipo_fita.clone(),
        Some(TipoMaterial::Outro) => t.tipo_outro.clone(),
        _ => t.tipo_chapa.clone(),
    }
}

/// O trecho da peça (posição na receita), se ela é da receita.
fn trecho_da_peca(p: &PecaFabricacao) -> Option<u8> {
    p.chave.as_ref().map(|c| c.trecho)
}

/// O nome da linha de um grupo (S6). Com peças de um trecho só, ou de nome dado pelo usuário, é o
/// nome da primeira peça, como sempre. Com peças de trechos diferentes e sem nome dado, é o nome
/// do papel seguido das letras de todos os trechos do grupo, em ordem e sem repetir ("Prateleira
/// regulável A, B"). O nome do papel vem da chave, e não de cortar a letra de `nome`.
fn nome_do_grupo(g: &Grupo<'_>) -> String {
    let p = g.primeira;
    let Some(chave) = p.chave.as_ref() else {
        return p.nome.clone();
    };
    if g.trechos.len() <= 1 || p.nome_do_usuario {
        return p.nome.clone();
    }
    let letras: Vec<String> = g
        .trechos
        .iter()
        .map(|t| modelo::nome_do_trecho(usize::from(*t)))
        .collect();
    format!("{} {}", chave.papel.descricao(), letras.join(", "))
}

/// Os lados da peça como a lista os escreve (ver "Primeiro lado" no módulo).
pub(crate) struct LadosNaLista {
    pub comprimento_corte: Medida,
    pub largura_corte: Medida,
    pub comprimento_final: Medida,
    pub largura_final: Medida,
    pub c1: Option<FitaDaBorda>,
    pub c2: Option<FitaDaBorda>,
    pub l1: Option<FitaDaBorda>,
    pub l2: Option<FitaDaBorda>,
    pub veio: Veio,
}

/// A peça girada 90 graus, na mesma face: o ponto (x, y) vai para (largura - y, x). Comprimento e
/// largura trocam, e cada fita vai para a borda que ocupa depois da volta. Girar quatro vezes volta
/// à peça original. O veio não muda aqui (ver [`lados_na_lista`]).
fn girar_90(l: LadosNaLista) -> LadosNaLista {
    LadosNaLista {
        comprimento_corte: l.largura_corte,
        largura_corte: l.comprimento_corte,
        comprimento_final: l.largura_final,
        largura_final: l.comprimento_final,
        c1: l.l1,
        c2: l.l2,
        l1: l.c2,
        l2: l.c1,
        veio: l.veio,
    }
}

/// Os lados da peça como a lista os escreve. Com `SentidoDoVeio`, a peça de veio na largura sai
/// girada; as outras não mudam. Depois da volta o veio corre no comprimento escrito, então o veio
/// vira `Comprimento`.
pub(crate) fn lados_na_lista(p: &PecaFabricacao, primeiro_lado: PrimeiroLado) -> LadosNaLista {
    let lados = LadosNaLista {
        comprimento_corte: p.comprimento_corte,
        largura_corte: p.largura_corte,
        comprimento_final: p.comprimento_final,
        largura_final: p.largura_final,
        c1: p.fitas.c1,
        c2: p.fitas.c2,
        l1: p.fitas.l1,
        l2: p.fitas.l2,
        veio: p.veio,
    };
    if primeiro_lado == PrimeiroLado::SentidoDoVeio && p.veio == Veio::Largura {
        LadosNaLista {
            veio: Veio::Comprimento,
            ..girar_90(lados)
        }
    } else {
        lados
    }
}

/// O cadastro da chapa do material: comprimento, largura e veio. `None` se o material não é chapa
/// (fita, outro ou sem cadastro). Usado pela lista e pelo `FB011`.
pub(crate) fn dados_da_chapa(
    projeto: &Projeto,
    id: Id<Material>,
) -> Option<(Medida, Medida, bool)> {
    match projeto.materiais().obter(id).map(|m| &m.tipo) {
        Some(TipoMaterial::Chapa {
            comprimento,
            largura,
            tem_veio,
            ..
        }) => Some((*comprimento, *largura, *tem_veio)),
        _ => None,
    }
}

/// O nome do material no catálogo, sempre (mesmo com código externo do sistema do perfil).
fn nome_do_catalogo(projeto: &Projeto, id: Id<Material>) -> String {
    projeto
        .materiais()
        .obter(id)
        .map(|m| m.nome.clone())
        .unwrap_or_default()
}

fn celula_de_peca(
    projeto: &Projeto,
    coluna: &Coluna,
    g: &Grupo<'_>,
    estilo: &Estilo<'_>,
) -> String {
    let p = g.primeira;
    let l = lados_na_lista(p, estilo.primeiro_lado);
    let med = |m: Medida| formatar_medida(m, estilo.formato);
    let (comp, larg) = match estilo.medida_enviada {
        MedidaEnviada::Final => (l.comprimento_final, l.largura_final),
        MedidaEnviada::Corte => (l.comprimento_corte, l.largura_corte),
    };
    match coluna.campo {
        CampoColuna::Numero => match estilo.numero_do_grupo {
            NumeroDoGrupo::Todos => g.numeros.join(" "),
            NumeroDoGrupo::Primeiro => g.numeros.first().copied().unwrap_or("").to_owned(),
        },
        CampoColuna::Nome => nome_do_grupo(g),
        CampoColuna::Quantidade => g.quantidade.to_string(),
        CampoColuna::ComprimentoCorte => med(l.comprimento_corte),
        CampoColuna::LarguraCorte => med(l.largura_corte),
        CampoColuna::Espessura => med(p.espessura),
        CampoColuna::Comprimento => med(comp),
        CampoColuna::Largura => med(larg),
        CampoColuna::Material => nome_do_material(projeto, p.material, estilo),
        CampoColuna::TipoMaterial => tipo_do_material(projeto, p.material, estilo),
        CampoColuna::Etiquetas | CampoColuna::Ambiente => p.nome_ambiente.clone(),
        CampoColuna::BordaYmin => celula_de_fita(projeto, l.c1, estilo),
        CampoColuna::BordaYmax => celula_de_fita(projeto, l.c2, estilo),
        CampoColuna::BordaXmin => celula_de_fita(projeto, l.l1, estilo),
        CampoColuna::BordaXmax => celula_de_fita(projeto, l.l2, estilo),
        CampoColuna::BordaInclinada => celula_de_borda_inclinada(projeto, p, estilo),
        // Como as outras fitas: `fita_como` decide (nome, código ou símbolo). O orçamento usa nome.
        CampoColuna::FitaDaBordaInclinada => p
            .borda_inclinada_principal()
            .map(|b| texto_da_fita(projeto, b.material, estilo))
            .unwrap_or_default(),
        CampoColuna::ComprimentoDaBordaInclinada => p
            .borda_inclinada_principal()
            .map(|b| formatar_medida(b.comprimento, estilo.formato))
            .unwrap_or_default(),
        CampoColuna::Veio => match l.veio {
            Veio::Comprimento => estilo.textos.veio_comprimento.clone(),
            Veio::Largura => estilo.textos.veio_largura.clone(),
            Veio::Indiferente => estilo.textos.veio_indiferente.clone(),
        },
        CampoColuna::Movel => p.nome_movel.clone(),
        CampoColuna::Observacao => observacao_da_peca(projeto, p, estilo),
        CampoColuna::NomeDoMaterial => nome_do_catalogo(projeto, p.material),
        CampoColuna::ChapaComprimento => dados_da_chapa(projeto, p.material)
            .map(|(c, _, _)| med(c))
            .unwrap_or_default(),
        CampoColuna::ChapaLargura => dados_da_chapa(projeto, p.material)
            .map(|(_, l, _)| med(l))
            .unwrap_or_default(),
        CampoColuna::ChapaTemVeio => match dados_da_chapa(projeto, p.material) {
            Some((_, _, true)) => estilo.textos.chapa_com_veio.clone(),
            Some((_, _, false)) => estilo.textos.chapa_sem_veio.clone(),
            None => String::new(),
        },
        CampoColuna::PodeGirar => {
            // Material que não é chapa não tem veio: a peça pode girar.
            let tem_veio = dados_da_chapa(projeto, p.material).is_some_and(|(_, _, v)| v);
            match orientacao_do_veio(tem_veio, p.veio) {
                Orientacao::Fixa { .. } => estilo.textos.nao_pode_girar.clone(),
                Orientacao::Livre => estilo.textos.pode_girar.clone(),
            }
        }
        CampoColuna::TextoFixo => coluna.texto.clone().unwrap_or_default(),
    }
}

/// A observação da peça: o lado do arremate e o trecho da receita a que ela pertence, ou `None`
/// se a peça não leva observação. A peça é a de `Papel::Fechamento` no índice par (`lado * 2`);
/// o retorno (índice ímpar) não leva. Usada pela lista (`observacao_da_peca`) e pelo `FB025`
/// (perfil sem a coluna `Observacao`), para a regra ficar em um lugar só.
pub(crate) fn observacao_do_arremate(p: &PecaFabricacao) -> Option<(LadoDoArremate, usize)> {
    let chave = p.chave.as_ref()?;
    if chave.papel != Papel::Fechamento || chave.indice % 2 != 0 {
        return None;
    }
    let lado = LadoDoArremate::de_indice(usize::from(chave.indice / 2))?;
    Some((lado, usize::from(chave.trecho)))
}

/// A observação da peça: a da frente de um arremate (a sobra para recorte em obra, N da receita do
/// móvel, no formato da lista, e que a borda do lado da parede/teto vai sem fita; sem a receita a
/// seu alcance, a frase sai sem o número), e o aviso de recorte (`com recorte: ver desenho`) quando
/// a peça tem recorte. As duas, com "; " entre elas, a do arremate primeiro.
fn observacao_da_peca(projeto: &Projeto, p: &PecaFabricacao, estilo: &Estilo<'_>) -> String {
    let mut frases: Vec<String> = Vec::new();
    if let Some((lado, trecho)) = observacao_do_arremate(p) {
        let sobra = projeto
            .moveis()
            .obter(p.movel)
            .and_then(|m| m.receita.as_ref())
            .and_then(|r| r.trecho(trecho))
            .and_then(|t| t.acabamentos.arremate_do_lado(lado))
            .map(|a| a.sobra.unwrap_or(SOBRA_PADRAO_DO_ARREMATE));
        let frase = "a borda do lado da parede/teto vai sem fita";
        frases.push(match sobra {
            Some(s) => format!(
                "inclui {} mm de sobra para recorte em obra; {frase}",
                formatar_medida(s, estilo.formato)
            ),
            None => format!("inclui sobra para recorte em obra; {frase}"),
        });
    }
    if p.tem_recorte() {
        frases.push("com recorte: ver desenho".to_string());
    }
    frases.join("; ")
}

fn celula_de_ferragem(coluna: &Coluna, f: &FerragemAgregada, estilo: &Estilo<'_>) -> String {
    match coluna.campo {
        CampoColuna::Nome | CampoColuna::NomeDoMaterial => f.nome.clone(),
        CampoColuna::Quantidade => f.quantidade.to_string(),
        CampoColuna::Material => match (estilo.sistema, &f.codigo_externo) {
            (Some(_), Some(c)) if !c.trim().is_empty() => c.clone(),
            _ => f.nome.clone(),
        },
        CampoColuna::TipoMaterial => estilo.textos.tipo_ferragem.clone(),
        CampoColuna::Etiquetas | CampoColuna::Ambiente => f.nome_ambiente.clone(),
        CampoColuna::TextoFixo => coluna.texto.clone().unwrap_or_default(),
        _ => String::new(),
    }
}

/// As linhas da lista (títulos, se o estilo pede; peças; ferragens), com as células como são:
/// sem escape, sem separador e sem fim de linha. Quem escreve o arquivo e quem copia para colar
/// partem daqui. `limite` conta linhas de dados (a de títulos não conta): primeiro as peças,
/// depois as ferragens, até completar. O agrupamento é o do projeto inteiro, senão a quantidade
/// sairia errada.
fn montar_linhas(
    projeto: &Projeto,
    estilo: &Estilo<'_>,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
    limite: usize,
) -> Vec<Vec<String>> {
    let mut linhas: Vec<Vec<String>> = Vec::new();
    if estilo.cabecalho {
        linhas.push(estilo.colunas.iter().map(|c| c.titulo.clone()).collect());
    }
    let mut de_pecas = 0usize;
    for g in agrupar(pecas, estilo.agrupar).iter().take(limite) {
        linhas.push(
            estilo
                .colunas
                .iter()
                .map(|c| celula_de_peca(projeto, c, g, estilo))
                .collect(),
        );
        de_pecas += 1;
    }
    let restam = limite.saturating_sub(de_pecas);
    for f in ferragens.iter().filter(|_| estilo.ferragens).take(restam) {
        linhas.push(
            estilo
                .colunas
                .iter()
                .map(|c| celula_de_ferragem(c, f, estilo))
                .collect(),
        );
    }
    linhas
}

fn escrever(
    projeto: &Projeto,
    estilo: &Estilo<'_>,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
) -> Vec<u8> {
    let sep = estilo.separador;
    let mut texto = String::new();
    for celulas in montar_linhas(projeto, estilo, pecas, ferragens, usize::MAX) {
        let campos: Vec<String> = celulas.iter().map(|c| escapar(c, sep)).collect();
        texto.push_str(&campos.join(&sep.to_string()));
        texto.push_str(FIM_DE_LINHA);
    }
    let mut bytes = Vec::with_capacity(texto.len() + 3);
    if estilo.bom {
        bytes.extend_from_slice(&BOM_UTF8);
    }
    bytes.extend_from_slice(texto.as_bytes());
    bytes
}

/// Escreve a lista de corte do perfil (ver o módulo). `pecas` e `ferragens` vêm de
/// [`pecas_do_projeto`](crate::pecas_do_projeto) e
/// [`ferragens_do_projeto`](crate::ferragens_do_projeto) com o mesmo perfil. Mesmos dados,
/// mesmos bytes.
pub fn escrever_lista(
    projeto: &Projeto,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
) -> Vec<u8> {
    escrever(projeto, &estilo_do_perfil(perfil), pecas, ferragens)
}

/// O estilo da lista do perfil: o que o arquivo e a cópia para colar escrevem.
fn estilo_do_perfil(perfil: &Perfil) -> Estilo<'_> {
    Estilo {
        colunas: &perfil.lista.colunas,
        separador: perfil.lista.separador.caractere(),
        // Sem a linha de títulos o BOM grudaria na primeira célula: não sai (ver "Codificação").
        bom: perfil.lista.codificacao == Codificacao::Utf8ComBom && perfil.lista.cabecalho,
        agrupar: perfil.lista.agrupar_iguais,
        numero_do_grupo: perfil.lista.numero_do_grupo,
        fita_como: perfil.lista.fita_como,
        medida_enviada: perfil.medidas.medida_enviada,
        formato: FormatoMedida {
            casas: Some(perfil.medidas.casas_decimais),
            separador: perfil.medidas.separador_decimal.caractere(),
            unidade: perfil.medidas.escrever_unidade,
        },
        sistema: perfil.identificacao.sistema_codigo_externo.as_deref(),
        ferragens: perfil.lista.incluir_ferragens,
        textos: &perfil.lista.textos,
        cabecalho: perfil.lista.cabecalho,
        primeiro_lado: perfil.lista.primeiro_lado,
    }
}

/// As linhas da lista para colar numa planilha ou no programa da central: as mesmas células do
/// arquivo, sempre separadas por tabulação, sem BOM e sem aspas (colar não é ler CSV). Tabulação,
/// `\r` ou `\n` dentro de uma célula viram um espaço (`\r\n` vira um só), senão quebrariam a linha
/// colada. Cada linha, a última inclusive, termina em `\r\n`, como o Excel copia.
///
/// Limite conhecido: célula que começa com =, +, - ou @ vira fórmula se for colada no Excel. O texto não é mudado, porque um apóstrofo de proteção chegaria à central como parte do nome.
pub fn linhas_para_colar(
    projeto: &Projeto,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
) -> String {
    let mut texto = String::new();
    for celulas in montar_linhas(
        projeto,
        &estilo_do_perfil(perfil),
        pecas,
        ferragens,
        usize::MAX,
    ) {
        let campos: Vec<String> = celulas.iter().map(|c| sem_quebra(c)).collect();
        texto.push_str(&campos.join("\t"));
        texto.push_str(FIM_DE_LINHA);
    }
    texto
}

/// As primeiras `quantas` linhas de dados da lista (peças e depois ferragens, sem a linha de
/// títulos), célula por célula, sem escape: a prévia da tela. O perfil pode ainda não passar em
/// `validar`.
pub fn primeiras_linhas(
    projeto: &Projeto,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
    quantas: usize,
) -> Vec<Vec<String>> {
    let estilo = Estilo {
        cabecalho: false,
        ..estilo_do_perfil(perfil)
    };
    montar_linhas(projeto, &estilo, pecas, ferragens, quantas)
}

/// Célula para colar: tabulação e quebras de linha viram espaço; `\r\n` vira um só.
fn sem_quebra(celula: &str) -> String {
    celula.replace("\r\n", " ").replace(['\t', '\r', '\n'], " ")
}

/// Escreve o `orcamento.csv`: lista no modelo OpenCutList com ferragens e ambiente, em formato
/// fixo, independente do formato do fornecedor (ver "Orçamento" no módulo). As peças vêm do
/// perfil (a medida de corte depende dele); o formato do arquivo, não.
pub fn escrever_orcamento(
    projeto: &Projeto,
    pecas: &[PecaFabricacao],
    ferragens: &[FerragemAgregada],
) -> Vec<u8> {
    let colunas = colunas_do_orcamento();
    // Textos do contrato com o Marcenaria App, não os do perfil.
    let textos = TextosDaLista::default();
    let estilo = Estilo {
        colunas: &colunas,
        separador: ';',
        bom: true,
        agrupar: true,
        numero_do_grupo: NumeroDoGrupo::Todos,
        fita_como: FitaComo::Nome,
        medida_enviada: MedidaEnviada::Final,
        formato: FormatoMedida {
            casas: None,
            separador: ',',
            unidade: false,
        },
        sistema: None,
        ferragens: true,
        textos: &textos,
        cabecalho: true,
        primeiro_lado: PrimeiroLado::Comprimento,
    };
    escrever(projeto, &estilo, pecas, ferragens)
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Uuid;

    /// Lados de uma peça 700 x 300, com uma fita de material diferente em cada borda: 1 em `c1`,
    /// 2 em `c2`, 3 em `l1` e 4 em `l2`. Corte e final diferem (a fita desconta 1 mm por borda),
    /// para que trocar uma medida pela outra apareça.
    fn lados_de_teste() -> LadosNaLista {
        let fita = |n: u128| {
            Some(FitaDaBorda {
                material: Id::de_uuid(Uuid::from_u128(n)),
                espessura: Medida::de_um(1_000),
                largura: Medida::de_um(22_000),
                descontada: Medida::ZERO,
            })
        };
        LadosNaLista {
            comprimento_corte: Medida::de_um(698_000),
            largura_corte: Medida::de_um(298_000),
            comprimento_final: Medida::de_um(700_000),
            largura_final: Medida::de_um(300_000),
            c1: fita(1),
            c2: fita(2),
            l1: fita(3),
            l2: fita(4),
            veio: Veio::Largura,
        }
    }

    fn material_da_fita(f: Option<FitaDaBorda>) -> Option<Id<Material>> {
        f.map(|f| f.material)
    }

    /// Uma volta: comprimento e largura trocam, e a fita de cada borda vai para a borda que ela ocupa
    /// depois da volta (C1 <- L1, C2 <- L2, L1 <- C2, L2 <- C1).
    #[test]
    fn girar_uma_vez_troca_medidas_e_fitas_das_bordas() {
        let g = girar_90(lados_de_teste());
        assert_eq!(g.comprimento_corte, Medida::de_um(298_000));
        assert_eq!(g.largura_corte, Medida::de_um(698_000));
        assert_eq!(g.comprimento_final, Medida::de_um(300_000));
        assert_eq!(g.largura_final, Medida::de_um(700_000));
        assert_eq!(
            material_da_fita(g.c1),
            Some(Id::de_uuid(Uuid::from_u128(3)))
        );
        assert_eq!(
            material_da_fita(g.c2),
            Some(Id::de_uuid(Uuid::from_u128(4)))
        );
        assert_eq!(
            material_da_fita(g.l1),
            Some(Id::de_uuid(Uuid::from_u128(2)))
        );
        assert_eq!(
            material_da_fita(g.l2),
            Some(Id::de_uuid(Uuid::from_u128(1)))
        );
    }

    /// Girar quatro vezes volta à peça original (propriedade da função pura).
    #[test]
    fn girar_quatro_vezes_volta_a_peca_original() {
        let original = lados_de_teste();
        let g = girar_90(girar_90(girar_90(girar_90(lados_de_teste()))));
        assert_eq!(g.comprimento_corte, original.comprimento_corte);
        assert_eq!(g.largura_corte, original.largura_corte);
        assert_eq!(g.comprimento_final, original.comprimento_final);
        assert_eq!(g.largura_final, original.largura_final);
        assert_eq!(g.veio, original.veio);
        for (girada, antiga) in [
            (g.c1, original.c1),
            (g.c2, original.c2),
            (g.l1, original.l1),
            (g.l2, original.l2),
        ] {
            assert_eq!(material_da_fita(girada), material_da_fita(antiga));
        }
    }

    fn exato() -> FormatoMedida {
        FormatoMedida {
            casas: None,
            separador: ',',
            unidade: false,
        }
    }

    fn fixo(casas: u8, separador: char, unidade: bool) -> FormatoMedida {
        FormatoMedida {
            casas: Some(casas),
            separador,
            unidade,
        }
    }

    #[test]
    fn escape_de_campos() {
        assert_eq!(escapar("simples", ';'), "simples");
        assert_eq!(escapar("a;b", ';'), "\"a;b\"");
        assert_eq!(escapar("a,b", ';'), "a,b");
        assert_eq!(escapar("a,b", ','), "\"a,b\"");
        assert_eq!(escapar("diz \"oi\"", ';'), "\"diz \"\"oi\"\"\"");
        assert_eq!(escapar("linha1\nlinha2", ';'), "\"linha1\nlinha2\"");
        assert_eq!(escapar("a\rb", ';'), "\"a\rb\"");
        assert_eq!(escapar("a\tb", '\t'), "\"a\tb\"");
        assert_eq!(escapar("", ';'), "");
    }

    #[test]
    fn medidas_com_casas_e_separador() {
        let m = Medida::de_um(716_500);
        assert_eq!(formatar_medida(m, fixo(1, ',', false)), "716,5");
        assert_eq!(formatar_medida(m, fixo(2, '.', false)), "716.50");
        assert_eq!(formatar_medida(m, fixo(0, ',', false)), "717");
        assert_eq!(formatar_medida(m, fixo(1, ',', true)), "716,5 mm");
        assert_eq!(
            formatar_medida(Medida::de_um(18_000), fixo(1, ',', false)),
            "18,0"
        );
        assert_eq!(
            formatar_medida(Medida::de_um(18_000), fixo(0, ',', false)),
            "18"
        );
        assert_eq!(
            formatar_medida(Medida::de_um(449_550), fixo(3, ',', false)),
            "449,550"
        );
        assert_eq!(
            formatar_medida(Medida::de_um(-1_250), fixo(2, '.', false)),
            "-1.25"
        );
        assert_eq!(formatar_medida(Medida::ZERO, fixo(1, ',', false)), "0,0");
    }

    /// As peças de dois trechos (um de cada), iguais e do `papel` dado. `ordem` diz de que trecho
    /// é cada uma, na ordem em que entram no projeto (e, portanto, na lista); `nome_da_primeira` é
    /// o nome dado pela pessoa à primeira, se houver.
    fn pecas_de_dois_trechos(
        papel: modelo::Papel,
        ordem: [u8; 2],
        nome_da_primeira: Option<&str>,
    ) -> Vec<PecaFabricacao> {
        use crate::peca::pecas_do_projeto;
        use crate::perfil::perfis_de_fabrica;
        use crate::testes_comuns::cena;

        let mut c = cena();
        for (k, (trecho, indice)) in ordem.into_iter().zip([1u16, 2]).enumerate() {
            let mut p = c.chapa(indice, 300.0, 200.0, 18.0, modelo::Fitas::default());
            p.nome = if k == 0 {
                nome_da_primeira.map(str::to_owned)
            } else {
                None
            };
            p.papel = papel.clone();
            p.origem = modelo::Origem::Gerada {
                chave: modelo::Chave::no_trecho(trecho, 1, papel.clone(), indice),
            };
            c.inserir(p);
        }
        // Um trecho B a mais, com o mesmo conteúdo, faz o móvel ter mais de um trecho.
        let movel = c.movel;
        c.projeto
            .transacao("dois trechos", |tx| {
                tx.alterar(movel, |m: &mut modelo::Movel| {
                    let r = m.receita.as_mut().unwrap();
                    let mut segundo = r.trechos[0].clone();
                    segundo.interior.no = 5;
                    r.trechos.push(segundo);
                    r.cantos.push(modelo::Canto {
                        virada: modelo::Lado::Direita,
                        passa: modelo::Passa::Primeiro,
                        tipo: modelo::TipoDeCanto::Cego,
                        regua: modelo::Medida::ZERO,
                    });
                    r.proximo_no = 6;
                })
            })
            .unwrap();
        pecas_do_projeto(&c.projeto, &perfis_de_fabrica().remove(2))
    }

    /// Nome do grupo de duas bases iguais, uma de cada trecho (ver `pecas_de_dois_trechos`).
    fn nome_do_grupo_de_duas_bases(ordem: [u8; 2], nome_da_primeira: Option<&str>) -> String {
        let pecas = pecas_de_dois_trechos(modelo::Papel::Base, ordem, nome_da_primeira);
        let grupos = agrupar(&pecas, true);
        let grupo = grupos
            .iter()
            .find(|g| g.quantidade == 2)
            .expect("as duas bases fazem um grupo");
        nome_do_grupo(grupo)
    }

    /// S6b: um grupo de peças iguais de trechos diferentes leva as letras de todos os trechos,
    /// em ordem; um grupo de um trecho só segue como antes.
    #[test]
    fn grupo_de_trechos_diferentes_leva_as_letras_de_todos() {
        assert_eq!(nome_do_grupo_de_duas_bases([0, 1], None), "Base A, B");
    }

    /// S6b: a letra vem em ordem mesmo quando a peça do trecho B abre o grupo.
    #[test]
    fn letras_do_grupo_saem_em_ordem_mesmo_com_o_b_primeiro() {
        assert_eq!(nome_do_grupo_de_duas_bases([1, 0], None), "Base A, B");
    }

    /// S6b: nome dado pela pessoa não ganha letra e não é cortado, mesmo que termine como uma
    /// letra de trecho ("Base A").
    #[test]
    fn nome_dado_pelo_usuario_nao_e_cortado_nem_ganha_letra() {
        assert_eq!(
            nome_do_grupo_de_duas_bases([0, 1], Some("Base A")),
            "Base A"
        );
        assert_eq!(
            nome_do_grupo_de_duas_bases([1, 0], Some("Prateleira B")),
            "Prateleira B"
        );
    }

    /// A régua de cada trecho que para leva a letra dele na lista de corte: "Régua de ajuste B".
    #[test]
    fn regua_de_ajuste_leva_a_letra_do_trecho_na_lista() {
        let pecas = pecas_de_dois_trechos(modelo::Papel::Regua, [1, 0], None);
        let mut nomes: Vec<&str> = pecas.iter().map(|p| p.nome.as_str()).collect();
        nomes.sort_unstable();
        assert_eq!(nomes, ["Régua de ajuste A", "Régua de ajuste B"]);
    }

    #[test]
    fn medidas_exatas_sem_zeros_a_direita() {
        assert_eq!(formatar_medida(Medida::de_um(716_500), exato()), "716,5");
        assert_eq!(formatar_medida(Medida::de_um(18_000), exato()), "18");
        assert_eq!(formatar_medida(Medida::de_um(716_450), exato()), "716,45");
        assert_eq!(formatar_medida(Medida::de_um(716_001), exato()), "716,001");
        assert_eq!(formatar_medida(Medida::ZERO, exato()), "0");
    }

    /// A medida exata da lista é a mesma do `modelo` (o quadro de peças usa a dele): mesmo texto para
    /// zero, inteiro, fração com zeros a direita, negativo.
    #[test]
    fn formatar_medida_exata_bate_com_o_modelo() {
        let casos = [
            (0, "0"),
            (18_000, "18"),
            (716_500, "716,5"),
            (716_001, "716,001"),
            (-1_250, "-1,25"),
            (-18_000, "-18"),
        ];
        for (um, texto) in casos {
            let medida = Medida::de_um(um);
            assert_eq!(
                formatar_medida(medida, exato()),
                modelo::medida_exata(medida)
            );
            assert_eq!(formatar_medida(medida, exato()), texto);
        }
    }
}
