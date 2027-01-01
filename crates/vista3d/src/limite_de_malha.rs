//! O que cabe no desenho: o teto **total** de triângulos que a cena pode ter desenhada de uma vez.
//!
//! A malha da cena não cabe, em cenas grandes, num buffer só da placa (`max_buffer_size` é 256 MiB nos
//! limites do Slint, ou 2 796 202 triângulos de 96 B). Por isso ela é repartida em **blocos** de GPU
//! ([`crate::blocos`]), cada um com o seu buffer, e o desenho cabe em qualquer placa que aceite um bloco.
//! O que limita a cena agora é o **orçamento de desenho**: [`TETO_TOTAL_TRIANGULOS`] triângulos, a meta de
//! desempenho numa integrada (notebook com Intel UHD, memória compartilhada). Passando dele, sai do desenho
//! da mais pesada para a mais leve, até caber: as peças de uma decoração importada (um nó do arquivo cada
//! uma, ver [`PecaDoObjeto`]) e as decorações que não se dividem disputam juntas; as chapas só em último
//! caso. Uma peça grande pode sair por um excesso pequeno. A escolha está em [`escolher_fora_do_desenho`].
//!
//! A conta é feita **antes** de qualquer bloco ([`ajustar_ao_teto_de_triangulos`]). Os ids dos objetos
//! não mudam (o objeto de fora continua na cena, com a malha vazia, ou sem as peças que saíram, para a
//! seleção e a medida da CPU, que usam a `CenaVista` do app) e o [`ExcessoDeMalha`] diz o que ficou de
//! fora (ids e nomes dos objetos inteiros, nomes das peças), para o app avisar a pessoa. A exportação de
//! imagem recusa uma cena com excesso (o render tem de ser fiel ao modelo).

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use crate::cena::{
    CenaVista, GrupoInterno, IdMalhaBase, InstanciaDeMalha, MalhaMundo, ObjetoVista, PecaDoObjeto,
    ReferenciaObjeto,
};
use crate::montagem::Vertice;

/// Bytes de um triângulo no buffer de vértices (três vértices, sem índice).
pub const BYTES_POR_TRIANGULO: u64 = 3 * size_of::<Vertice>() as u64;

/// O teto total de triângulos desenhados de uma vez (8 milhões). É uma meta de desempenho, não um
/// limite da placa: a malha vai em blocos ([`crate::blocos`]), então uma cena até este teto cabe em
/// qualquer placa que aceite um bloco. Acima dele, o [`ajustar_ao_teto_de_triangulos`] deixa de fora
/// as peças mais pesadas de decorações importadas e, se preciso, as decorações inteiras mais pesadas.
pub const TETO_TOTAL_TRIANGULOS: u64 = 8_000_000;

/// O que ficou de fora do desenho porque a cena passa do teto total de triângulos (ver
/// [`TETO_TOTAL_TRIANGULOS`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExcessoDeMalha {
    /// Triângulos da cena inteira.
    pub triangulos: u64,
    /// O teto total de triângulos desenhados (ver [`TETO_TOTAL_TRIANGULOS`]).
    pub limite_de_triangulos: u64,
    /// Ids dos objetos que saíram inteiros do desenho (a cena do app continua com eles).
    pub omitidos: Vec<u32>,
    /// Os nomes desses objetos, na mesma ordem (os da cena do app, para o aviso dizer quais).
    pub nomes: Vec<String>,
    /// Triângulos que saíram do desenho, objetos inteiros e peças (ver [`pecas`](Self::pecas)).
    pub triangulos_omitidos: u64,
    /// Quantos dos omitidos são decorações importadas (o resto são chapas, em último caso).
    pub decoracoes_omitidas: usize,
    /// Peças que ficaram de fora de objetos que continuam aparecendo.
    pub pecas: Vec<PecaForaDoDesenho>,
}

/// Uma peça de uma decoração que saiu do desenho, mas que a decoração continua aparecendo sem ela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PecaForaDoDesenho {
    /// Id do objeto a que a peça pertence.
    pub objeto: u32,
    /// O nome do objeto (a decoração), para o aviso.
    pub nome_do_objeto: String,
    /// O nome da peça (ver [`PecaDoObjeto::nome`]). Pode ser vazio.
    pub nome: String,
    /// Triângulos da peça.
    pub triangulos: u64,
}

/// Um objeto da cena, do jeito que a escolha do teto precisa dele (ver [`escolher_fora_do_desenho`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntradaDoTeto {
    /// Se o objeto é uma decoração importada. Só decoração se divide em peças: chapa sai sempre inteira.
    pub e_decoracao: bool,
    /// Triângulos do objeto inteiro.
    pub triangulos: u64,
    /// Triângulos de cada peça, em ordem. Vazio = o objeto não se divide.
    pub pecas: Vec<u64>,
}

/// Um pedaço que sai do desenho: o objeto (índice em `entradas`), a peça dele (`None` = o objeto
/// inteiro) e os triângulos dele.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForaDoDesenho {
    pub objeto: usize,
    pub peca: Option<usize>,
    pub triangulos: u64,
}

/// Escolhe o que sai do desenho para a cena caber em `teto` triângulos. Devolve os pedaços na ordem de
/// saída (vazio se a cena cabe).
///
/// Um objeto só se divide em peças se é decoração, tem duas peças ou mais e a soma delas é o total do
/// objeto; senão ele é um candidato só, inteiro. Candidato com zero triângulos não entra. A ordem é
/// `(!e_decoracao, Reverse(triângulos do candidato), objeto, Reverse(peça))`: decorações antes das chapas,
/// do maior para o menor, e no empate a última peça sai antes da primeira, que é a base das cópias.
pub fn escolher_fora_do_desenho(entradas: &[EntradaDoTeto], teto: u64) -> Vec<ForaDoDesenho> {
    let total: u64 = entradas.iter().map(|e| e.triangulos).sum();
    if total <= teto {
        return Vec::new();
    }
    let mut candidatos: Vec<ForaDoDesenho> = Vec::new();
    for (objeto, e) in entradas.iter().enumerate() {
        let divide =
            e.e_decoracao && e.pecas.len() >= 2 && e.pecas.iter().sum::<u64>() == e.triangulos;
        if divide {
            for (peca, &n) in e.pecas.iter().enumerate() {
                if n > 0 {
                    candidatos.push(ForaDoDesenho {
                        objeto,
                        peca: Some(peca),
                        triangulos: n,
                    });
                }
            }
        } else if e.triangulos > 0 {
            candidatos.push(ForaDoDesenho {
                objeto,
                peca: None,
                triangulos: e.triangulos,
            });
        }
    }
    candidatos.sort_by_key(|c| {
        (
            !entradas[c.objeto].e_decoracao,
            Reverse(c.triangulos),
            c.objeto,
            Reverse(c.peca),
        )
    });
    let mut restam = total;
    let mut saida = Vec::new();
    for c in candidatos {
        if restam <= teto {
            break;
        }
        restam -= c.triangulos;
        saida.push(c);
    }
    saida
}

/// Quantidade de triângulos em português, com a unidade: `900` vira "900 triângulos", `1` "1
/// triângulo", `43 690` "44 mil triângulos", `241 000` "241 mil triângulos"; de um milhão para
/// cima, com uma casa e o "de" que o português pede depois de "milhão": `1 000 000` vira "1
/// milhão de triângulos", `1 300 000` "1,3 milhão de triângulos" (singular até 2), `2 893 908`
/// "2,9 milhões de triângulos".
pub fn triangulos_em_texto(n: u64) -> String {
    if n >= 999_500 {
        // Em décimos de milhão, arredondado (999 500 já é "1 milhão", não "1000 mil").
        let decimos = (n + 50_000) / 100_000;
        let (inteiro, casa) = (decimos / 10, decimos % 10);
        let numero = if casa == 0 {
            inteiro.to_string()
        } else {
            format!("{inteiro},{casa}")
        };
        // "1 milhão", "1,3 milhão", "1,9 milhão"; de 2 em diante "milhões".
        let unidade = if decimos < 20 { "milhão" } else { "milhões" };
        format!("{numero} {unidade} de triângulos")
    } else if n >= 1_000 {
        format!("{} mil triângulos", (n + 500) / 1_000)
    } else if n == 1 {
        "1 triângulo".to_string()
    } else {
        format!("{n} triângulos")
    }
}

/// Os nomes dos que ficaram de fora em português: "A", "A e B", "A, B e C" e, passando de
/// [`NOMES_NO_AVISO`], "A, B, C e mais N".
fn lista_de_nomes(nomes: &[String]) -> String {
    match nomes {
        [] => String::new(),
        [um] => um.clone(),
        _ if nomes.len() <= NOMES_NO_AVISO => juntar_com_e(nomes),
        _ => format!(
            "{} e mais {}",
            nomes[..NOMES_NO_AVISO].join(", "),
            nomes.len() - NOMES_NO_AVISO
        ),
    }
}

/// Os itens em português, sem cortar: "A", "A e B", "A, B e C". Cada item já é uma frase, então
/// nenhum vira "e mais N".
fn juntar_com_e(itens: &[String]) -> String {
    match itens.split_last() {
        None => String::new(),
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
    }
}

/// Quantos nomes o aviso cita antes de dizer "e mais N".
const NOMES_NO_AVISO: usize = 3;

impl ExcessoDeMalha {
    /// O aviso sem o conselho final: quanto a cena tem, quanto cabe e o que ficou de fora.
    pub fn resumo(&self) -> String {
        let mut t = String::new();
        self.escrever_resumo(&mut t).expect("escrever em String");
        t
    }

    /// Os itens de fora, para a frase: primeiro os nomes dos objetos inteiros, depois um item por
    /// objeto com peças de fora, na ordem de aparição. Cada um desses objetos vira "N peças de Casa
    /// (A, B e mais M)": nomes sem repetir e sem os vazios, até três; "e mais M" conta as peças que não
    /// têm um dos nomes citados (as sem nome entram).
    fn itens_de_fora(&self) -> Vec<String> {
        let mut itens: Vec<String> = self.nomes.clone();
        // As peças por objeto numa passada: `posicao` leva o id ao grupo, na ordem de aparição.
        let mut posicao: HashMap<u32, usize> = HashMap::new();
        let mut grupos: Vec<Vec<&PecaForaDoDesenho>> = Vec::new();
        for p in &self.pecas {
            let k = *posicao.entry(p.objeto).or_insert_with(|| {
                grupos.push(Vec::new());
                grupos.len() - 1
            });
            grupos[k].push(p);
        }
        for do_objeto in grupos {
            let qtd = do_objeto.len();
            let nome_do_objeto = if do_objeto[0].nome_do_objeto.trim().is_empty() {
                "um modelo sem nome".to_owned()
            } else {
                do_objeto[0].nome_do_objeto.clone()
            };
            let mut citados: Vec<&str> = Vec::new();
            for p in &do_objeto {
                if !p.nome.is_empty()
                    && !citados.contains(&p.nome.as_str())
                    && citados.len() < NOMES_NO_AVISO
                {
                    citados.push(&p.nome);
                }
            }
            let sem_citado = do_objeto
                .iter()
                .filter(|p| !citados.contains(&p.nome.as_str()))
                .count();
            let palavra = if qtd == 1 { "peça" } else { "peças" };
            let mut item = format!("{qtd} {palavra} de {nome_do_objeto}");
            if !citados.is_empty() {
                let nomes: Vec<String> = citados.iter().map(|s| s.to_string()).collect();
                let lista = if sem_citado == 0 {
                    lista_de_nomes(&nomes)
                } else {
                    format!("{} e mais {sem_citado}", nomes.join(", "))
                };
                item = format!("{item} ({lista})");
            }
            itens.push(item);
        }
        itens
    }

    fn escrever_resumo(&self, f: &mut impl fmt::Write) -> fmt::Result {
        let n = self.omitidos.len();
        write!(
            f,
            "A cena tem {}, acima do que o desenho aceita ({}). ",
            triangulos_em_texto(self.triangulos),
            triangulos_em_texto(self.limite_de_triangulos),
        )?;
        if !self.pecas.is_empty() {
            // Com peças: a contagem final vem com vírgula, para não empilhar dois parênteses.
            let total = n + self.pecas.len();
            let (verbo, no_total) = if total == 1 {
                ("Ficou", "")
            } else {
                ("Ficaram", " no total")
            };
            write!(
                f,
                "{verbo} de fora do desenho: {}, {}{no_total}.",
                lista_de_nomes(&self.itens_de_fora()),
                triangulos_em_texto(self.triangulos_omitidos),
            )?;
            return Ok(());
        }
        // Quais ficaram de fora, pelo nome (a pessoa precisa saber o que ocultar ou trocar).
        if self.nomes.is_empty() {
            write!(
                f,
                "{}",
                if n == 1 {
                    "1 objeto não é desenhado".to_string()
                } else {
                    format!("{n} objetos não são desenhados")
                }
            )?;
        } else {
            write!(
                f,
                "{} de fora do desenho: {}",
                if n == 1 { "Ficou" } else { "Ficaram" },
                lista_de_nomes(&self.nomes),
            )?;
        }
        let triangulos = triangulos_em_texto(self.triangulos_omitidos);
        if n == 1 {
            write!(f, " ({triangulos}).")?;
        } else {
            write!(f, " ({triangulos} no total).")?;
        }
        Ok(())
    }
}

impl fmt::Display for ExcessoDeMalha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tail = if self.decoracoes_omitidas == self.omitidos.len() {
            "as decorações mais pesadas"
        } else {
            "os objetos mais pesados"
        };
        self.escrever_resumo(f)?;
        write!(f, " Oculte ou troque {tail} para ver a cena inteira.")
    }
}

/// As peças de um objeto, se cobrem a malha inteira em faixas contíguas e não vazias que começam em 0 e
/// terminam no fim da malha. Senão, nenhuma: o objeto então só pode sair inteiro.
fn pecas_validas(o: &ObjetoVista) -> &[PecaDoObjeto] {
    let mut esperado: u32 = 0;
    for p in o.pecas.iter() {
        if p.triangulos.start != esperado || p.triangulos.end <= p.triangulos.start {
            return &[];
        }
        esperado = p.triangulos.end;
    }
    if esperado as usize == o.malha.triangulos.len() {
        &o.pecas[..]
    } else {
        &[]
    }
}

/// Mantém só os valores dos triângulos que ficam.
fn filtrar<T: Clone>(valores: &[T], fica: &[bool]) -> Vec<T> {
    let quantos = fica.iter().filter(|&&f| f).count();
    let mut saida = Vec::with_capacity(quantos);
    saida.extend(
        valores
            .iter()
            .zip(fica)
            .filter(|&(_, &f)| f)
            .map(|(v, _)| v.clone()),
    );
    saida
}

/// Como [`filtrar`], mas uma lista vazia continua vazia, e uma mais curta que os triângulos vale o padrão
/// para os que faltam ("sem entrada vale 0").
fn filtrar_com_padrao<T: Clone + Default>(valores: &[T], fica: &[bool]) -> Vec<T> {
    if valores.is_empty() {
        return Vec::new();
    }
    let quantos = fica.iter().filter(|&&f| f).count();
    let mut saida = Vec::with_capacity(quantos);
    for (i, _) in fica.iter().enumerate().filter(|&(_, &f)| f) {
        saida.push(valores.get(i).cloned().unwrap_or_default());
    }
    saida
}

/// Os lados de uma aresta, em ordem crescente (para comparar pares sem se importar com a ordem).
fn par_ordenado(a: u32, b: u32) -> [u32; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// As arestas que ficam depois de tirar os triângulos que saem (`fica` diz quais ficam). Uma aresta fica se
/// é lado de algum triângulo que ficou. Sem olhar cada triângulo: marca os vértices usados pelos que
/// ficaram e pelos que saíram; a aresta com uma ponta fora dos que ficaram sai; a com as duas pontas
/// usadas só pelos que ficaram, ou com ao menos uma ponta que não é dos que saíram, fica; só a que tem as
/// duas pontas nos dois conjuntos consulta os lados dos triângulos que ficaram.
fn arestas_depois_do_corte(m: &MalhaMundo, fica: &[bool]) -> Vec<[u32; 2]> {
    let nv = m.posicoes.len();
    let mut usado_fica = vec![false; nv];
    let mut usado_sai = vec![false; nv];
    for (tri, &f) in m.triangulos.iter().zip(fica) {
        let alvo = if f { &mut usado_fica } else { &mut usado_sai };
        for &v in tri {
            if let Some(x) = alvo.get_mut(v as usize) {
                *x = true;
            }
        }
    }
    let ficou = |v: u32| usado_fica.get(v as usize).copied().unwrap_or(false);
    let saiu = |v: u32| usado_sai.get(v as usize).copied().unwrap_or(false);
    let mut lados_dos_que_ficaram: HashSet<[u32; 2]> = HashSet::new();
    for (tri, &f) in m.triangulos.iter().zip(fica) {
        if !f {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            if ficou(a) && saiu(a) && ficou(b) && saiu(b) {
                lados_dos_que_ficaram.insert(par_ordenado(a, b));
            }
        }
    }
    let mut saida: Vec<[u32; 2]> = m
        .arestas
        .iter()
        .filter(|&&[a, b]| {
            if !(ficou(a) && ficou(b)) {
                return false;
            }
            if !(saiu(a) && saiu(b)) {
                return true;
            }
            lados_dos_que_ficaram.contains(&par_ordenado(a, b))
        })
        .copied()
        .collect();
    saida.shrink_to_fit();
    saida
}

/// Os grupos internos depois do corte: uma faixa só se mantém se é igual à faixa de uma peça que ficou (e
/// vai para a faixa nova dela). Cópia que saiu sai do grupo; grupo com a base fora, ou sem cópia que
/// ficou, sai inteiro.
fn grupos_depois_do_corte(
    grupos: &[GrupoInterno],
    pecas: &[PecaDoObjeto],
    novas: &[Option<Range<u32>>],
) -> Vec<GrupoInterno> {
    // As peças válidas vêm em ordem de início (faixas contíguas e não vazias): a busca acha a peça da faixa
    // em log(n), e a peça achada tem de ter exatamente a faixa pedida.
    let faixa_nova = |r: &Range<u32>| -> Option<Range<u32>> {
        let idx = pecas
            .binary_search_by_key(&r.start, |p| p.triangulos.start)
            .ok()?;
        if pecas[idx].triangulos != *r {
            return None;
        }
        novas[idx].clone()
    };
    grupos
        .iter()
        .filter_map(|g| {
            let base = faixa_nova(&g.base)?;
            let copias: Vec<(Range<u32>, _)> = g
                .copias
                .iter()
                .filter_map(|(r, t)| faixa_nova(r).map(|n| (n, *t)))
                .collect();
            (!copias.is_empty()).then_some(GrupoInterno { base, copias })
        })
        .collect()
}

/// Os triângulos que ficam quando saem as peças `fora` (índices em `pecas`) de uma malha de `n` triângulos:
/// `true` = fica.
fn mascara_sem_pecas(n: usize, pecas: &[PecaDoObjeto], fora: &[usize]) -> Vec<bool> {
    let mut fica = vec![true; n];
    for &j in fora {
        for t in pecas[j].triangulos.clone() {
            fica[t as usize] = false;
        }
    }
    fica
}

/// A malha sem os triângulos que `fica` tira. Serve ao objeto cortado e à base cortada de um grupo de
/// cópias (ver [`ajustar_ao_teto_de_triangulos`]).
fn malha_sem_pecas(m: &MalhaMundo, fica: &[bool]) -> MalhaMundo {
    MalhaMundo {
        // As posições ficam inteiras, como no objeto: o UV do Realista usa o canto da caixa da malha, e a base
        // cortada tem de ter a mesma caixa que a do objeto.
        posicoes: m.posicoes.clone(),
        triangulos: filtrar(&m.triangulos, fica),
        cores: filtrar(&m.cores, fica),
        aparencias: filtrar_com_padrao(&m.aparencias, fica),
        uvs: filtrar_com_padrao(&m.uvs, fica),
        arestas: arestas_depois_do_corte(m, fica),
    }
}

/// O objeto com parte das peças fora (`fora` são os índices delas em `pecas`, que são as válidas): a
/// malha sem os triângulos delas, e as peças e os grupos que ficaram. Sem instância: quem reaponta a base
/// cortada de um grupo é o [`ajustar_ao_teto_de_triangulos`].
fn objeto_sem_pecas(o: &ObjetoVista, pecas: &[PecaDoObjeto], fora: &[usize]) -> ObjetoVista {
    let mut sai = vec![false; pecas.len()];
    for &j in fora {
        sai[j] = true;
    }
    let mut novas: Vec<Option<Range<u32>>> = Vec::with_capacity(pecas.len());
    let mut inicio: u32 = 0;
    for (j, p) in pecas.iter().enumerate() {
        if sai[j] {
            novas.push(None);
        } else {
            let tamanho = p.triangulos.len() as u32;
            novas.push(Some(inicio..inicio + tamanho));
            inicio += tamanho;
        }
    }
    let fica = mascara_sem_pecas(o.malha.triangulos.len(), pecas, fora);
    let pecas_que_ficaram: Vec<PecaDoObjeto> = pecas
        .iter()
        .zip(&novas)
        .filter_map(|(p, n)| {
            n.clone().map(|faixa| PecaDoObjeto {
                nome: p.nome.clone(),
                no: p.no,
                triangulos: faixa,
            })
        })
        .collect();
    ObjetoVista {
        id: o.id,
        referencia: o.referencia,
        nome: o.nome.clone(),
        malha: malha_sem_pecas(&o.malha, &fica),
        caixa: o.caixa,
        papel: o.papel.clone(),
        dimensoes_mm: o.dimensoes_mm,
        portadora: o.portadora,
        instancia: None,
        soltas: o.soltas.clone(),
        afastamento_do_desenho_mm: o.afastamento_do_desenho_mm,
        esmaecido: o.esmaecido,
        grupos_internos: grupos_depois_do_corte(&o.grupos_internos, pecas, &novas),
        pecas: pecas_que_ficaram.into(),
    }
}

/// A cena como o desenho a recebe com um teto de `teto_triangulos` triângulos: a própria cena se
/// cabe (nada é copiado), senão uma cópia em que sai do desenho o necessário (ver o módulo e
/// [`escolher_fora_do_desenho`]), e o aviso do que ficou de fora. Determinística: a ordem é a de
/// [`escolher_fora_do_desenho`].
pub fn ajustar_ao_teto_de_triangulos(
    cena: Arc<CenaVista>,
    teto_triangulos: u64,
) -> (Arc<CenaVista>, Option<ExcessoDeMalha>) {
    let triangulos: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    if triangulos <= teto_triangulos {
        return (cena, None);
    }
    let pecas: Vec<&[PecaDoObjeto]> = cena.objetos.iter().map(pecas_validas).collect();
    let entradas: Vec<EntradaDoTeto> = cena
        .objetos
        .iter()
        .zip(&pecas)
        .map(|(o, p)| EntradaDoTeto {
            e_decoracao: matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }),
            triangulos: o.malha.triangulos.len() as u64,
            pecas: p.iter().map(|q| q.triangulos.len() as u64).collect(),
        })
        .collect();
    let saida = escolher_fora_do_desenho(&entradas, teto_triangulos);
    let n = cena.objetos.len();
    let mut pecas_fora: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut inteiro = vec![false; n];
    let mut ultima = vec![0usize; n];
    for (pos, s) in saida.iter().enumerate() {
        match s.peca {
            None => inteiro[s.objeto] = true,
            Some(j) => pecas_fora[s.objeto].push(j),
        }
        ultima[s.objeto] = pos;
    }
    // Sai inteiro: o próprio objeto, ou todas as peças dele.
    let fora_inteiro: Vec<bool> = (0..n)
        .map(|i| inteiro[i] || (!pecas_fora[i].is_empty() && pecas_fora[i].len() == pecas[i].len()))
        .collect();
    let mut omitidos = Vec::new();
    let mut nomes = Vec::new();
    let mut decoracoes_omitidas = 0;
    for (pos, s) in saida.iter().enumerate() {
        let i = s.objeto;
        // O objeto inteiro sai na posição da última peça (ou dele, se saiu inteiro).
        if fora_inteiro[i] && ultima[i] == pos {
            let o = &cena.objetos[i];
            omitidos.push(o.id);
            nomes.push(o.nome.clone());
            if entradas[i].e_decoracao {
                decoracoes_omitidas += 1;
            }
        }
    }
    let mut pecas_de_fora = Vec::new();
    for s in &saida {
        let i = s.objeto;
        let (Some(j), false) = (s.peca, fora_inteiro[i]) else {
            continue;
        };
        let o = &cena.objetos[i];
        pecas_de_fora.push(PecaForaDoDesenho {
            objeto: o.id,
            nome_do_objeto: o.nome.clone(),
            nome: pecas[i][j].nome.clone(),
            triangulos: s.triangulos,
        });
    }
    let triangulos_omitidos: u64 = saida.iter().map(|s| s.triangulos).sum();
    let mut objetos: Vec<ObjetoVista> = cena
        .objetos
        .iter()
        .enumerate()
        .map(|(i, o)| {
            if fora_inteiro[i] {
                ObjetoVista {
                    id: o.id,
                    referencia: o.referencia,
                    nome: o.nome.clone(),
                    malha: MalhaMundo::default(),
                    caixa: o.caixa,
                    papel: o.papel.clone(),
                    dimensoes_mm: o.dimensoes_mm,
                    portadora: o.portadora,
                    instancia: None,
                    soltas: Vec::new(),
                    afastamento_do_desenho_mm: o.afastamento_do_desenho_mm,
                    esmaecido: o.esmaecido,
                    grupos_internos: Vec::new(),
                    pecas: Arc::default(),
                }
            } else if !pecas_fora[i].is_empty() {
                objeto_sem_pecas(o, pecas[i], &pecas_fora[i])
            } else {
                o.clone()
            }
        })
        .collect();
    // Cópias cortadas do mesmo jeito (mesma base, mesmas peças fora) dividem uma base cortada só: ela entra
    // no fim de `malhas_base` e cada cópia aponta para ela, com a mesma transformação. As bases antigas ficam
    // onde estão. Um grupo só vale com duas cópias ou mais, com a base registrada e do tamanho da malha.
    let mut malhas_base = cena.malhas_base.clone();
    let mut grupos: BTreeMap<(IdMalhaBase, Vec<usize>), Vec<usize>> = BTreeMap::new();
    for (i, o) in cena.objetos.iter().enumerate() {
        if fora_inteiro[i] || pecas_fora[i].is_empty() {
            continue;
        }
        let Some(instancia) = o.instancia else {
            continue;
        };
        let mut saem = pecas_fora[i].clone();
        saem.sort_unstable();
        grupos.entry((instancia.base, saem)).or_default().push(i);
    }
    for ((base, saem), mut membros) in grupos {
        let Some(malha_da_base) = cena.malhas_base.get(base as usize) else {
            continue;
        };
        let tamanho = malha_da_base.triangulos.len();
        membros.retain(|&i| cena.objetos[i].malha.triangulos.len() == tamanho);
        if membros.len() < 2 {
            continue;
        }
        let fica = mascara_sem_pecas(tamanho, pecas[membros[0]], &saem);
        let nova = malhas_base.len() as IdMalhaBase;
        malhas_base.push(malha_sem_pecas(malha_da_base, &fica));
        for i in membros {
            if let Some(instancia) = cena.objetos[i].instancia {
                objetos[i].instancia = Some(InstanciaDeMalha {
                    base: nova,
                    transformacao: instancia.transformacao,
                });
            }
        }
    }
    let ajustada = CenaVista {
        objetos,
        aparencias: cena.aparencias.clone(),
        texturas: cena.texturas.clone(),
        dimensoes_dos_grupos: cena.dimensoes_dos_grupos.clone(),
        malhas_base,
    };
    (
        Arc::new(ajustada),
        Some(ExcessoDeMalha {
            triangulos,
            limite_de_triangulos: teto_triangulos,
            omitidos,
            nomes,
            triangulos_omitidos,
            decoracoes_omitidas,
            pecas: pecas_de_fora,
        }),
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Id, Transformacao};

    /// Uma malha de `n` triângulos (todos o mesmo, só para contar).
    fn malha(n: usize) -> MalhaMundo {
        MalhaMundo {
            posicoes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangulos: vec![[0, 1, 2]; n],
            cores: vec![[200, 200, 200, 255]; n],
            ..MalhaMundo::default()
        }
    }

    fn cena(tamanhos: &[(bool, usize)]) -> CenaVista {
        let mut c = CenaVista::vazia();
        for (i, (decoracao, n)) in tamanhos.iter().enumerate() {
            let referencia = if *decoracao {
                ReferenciaObjeto::Decoracao { malha: Id::novo() }
            } else {
                ReferenciaObjeto::Chapa {
                    chapa: Id::novo(),
                    movel: Id::novo(),
                }
            };
            c.adicionar(referencia, format!("obj{i}"), malha(*n));
        }
        c
    }

    /// Malha de triângulos que usam só três vértices (o que basta para contar), com a cor dada por triângulo.
    fn malha_colorida(cores: &[[u8; 4]]) -> MalhaMundo {
        MalhaMundo {
            posicoes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangulos: vec![[0, 1, 2]; cores.len()],
            cores: cores.to_vec(),
            ..MalhaMundo::default()
        }
    }

    /// Cor de cada triângulo de uma peça `k` (a cor é `[k + 1, 0, 0, 255]`, para ver de qual peça ela é).
    fn cores_por_peca(tamanhos: &[usize]) -> Vec<[u8; 4]> {
        tamanhos
            .iter()
            .enumerate()
            .flat_map(|(k, &n)| std::iter::repeat_n([k as u8 + 1, 0, 0, 255], n))
            .collect()
    }

    /// Adiciona uma decoração com a malha e as peças (nome e faixa de triângulos) dadas; devolve o id.
    fn decoracao(
        c: &mut CenaVista,
        nome: &str,
        malha: MalhaMundo,
        pecas: &[(&str, Range<u32>)],
    ) -> u32 {
        let id = c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            malha,
        );
        c.objetos[id as usize - 1].pecas = pecas
            .iter()
            .enumerate()
            .map(|(k, (n, r))| PecaDoObjeto {
                no: k as u32,
                nome: n.to_string(),
                triangulos: r.clone(),
            })
            .collect();
        id
    }

    /// Decoração com uma peça por `(nome, triângulos)`, na ordem, com a cor da peça `k` = `[k + 1, 0, 0, 255]`.
    fn decoracao_de_pecas(c: &mut CenaVista, nome: &str, pecas: &[(&str, usize)]) -> u32 {
        let tamanhos: Vec<usize> = pecas.iter().map(|p| p.1).collect();
        let mut inicio = 0u32;
        let faixas: Vec<(&str, Range<u32>)> = pecas
            .iter()
            .map(|(n, t)| {
                let r = inicio..inicio + *t as u32;
                inicio += *t as u32;
                (*n, r)
            })
            .collect();
        decoracao(c, nome, malha_colorida(&cores_por_peca(&tamanhos)), &faixas)
    }

    #[test]
    fn cena_que_cabe_volta_a_mesma_sem_copia() {
        let c = Arc::new(cena(&[(false, 100), (true, 300)]));
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::clone(&c), 400);
        assert!(excesso.is_none());
        assert!(Arc::ptr_eq(&c, &r));
    }

    #[test]
    fn cena_acima_do_limite_deixa_de_fora_a_maior_decoracao_e_guarda_os_ids() {
        // 100 (chapa) + 300 + 150 (decorações) = 550; o limite é 420.
        let c = Arc::new(cena(&[(false, 100), (true, 300), (true, 150)]));
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::clone(&c), 420);
        let e = excesso.expect("a cena não cabe");
        assert_eq!(e.triangulos, 550);
        assert_eq!(e.limite_de_triangulos, 420);
        assert_eq!(e.omitidos, vec![2]);
        assert_eq!(e.triangulos_omitidos, 300);
        assert_eq!(e.decoracoes_omitidas, 1);
        // Os ids e os nomes ficam; só a malha do objeto de fora esvazia.
        assert_eq!(r.objetos.len(), 3);
        assert_eq!(r.objetos[1].id, 2);
        assert!(r.objetos[1].malha.triangulos.is_empty());
        assert_eq!(r.objetos[0].malha.triangulos.len(), 100);
        assert_eq!(r.objetos[2].malha.triangulos.len(), 150);
        // A cena do app não foi tocada.
        assert_eq!(c.objetos[1].malha.triangulos.len(), 300);
    }

    #[test]
    fn deixa_de_fora_so_o_necessario_e_chapa_so_em_ultimo_caso() {
        // Uma chapa enorme e duas decorações: as decorações saem primeiro, depois a chapa.
        let c = Arc::new(cena(&[(false, 500), (true, 100), (true, 80)]));
        let (r, e) = ajustar_ao_teto_de_triangulos(Arc::clone(&c), 600);
        assert_eq!(e.expect("não cabe").omitidos, vec![2]);
        assert_eq!(r.objetos[0].malha.triangulos.len(), 500);
        let (r, e) = ajustar_ao_teto_de_triangulos(c, 450);
        let e = e.expect("não cabe");
        assert_eq!(e.omitidos, vec![2, 3, 1]);
        assert_eq!(e.decoracoes_omitidas, 2);
        assert!(r.objetos.iter().all(|o| o.malha.triangulos.is_empty()));
    }

    #[test]
    fn a_escolha_e_deterministica_e_o_empate_vai_pelo_indice() {
        let c = Arc::new(cena(&[(true, 200), (true, 200), (true, 200)]));
        let a = ajustar_ao_teto_de_triangulos(Arc::clone(&c), 450).1;
        let b = ajustar_ao_teto_de_triangulos(c, 450).1;
        assert_eq!(a, b);
        assert_eq!(a.expect("não cabe").omitidos, vec![1]);
    }

    #[test]
    fn as_arestas_nao_entram_no_teto_do_desenho_elas_vao_em_blocos() {
        let mut c = cena(&[(true, 10), (true, 10)]);
        c.objetos[0].malha.arestas = vec![[0, 1]; 100_000];
        let (r, e) = ajustar_ao_teto_de_triangulos(Arc::new(c), 20);
        assert!(e.is_none());
        assert_eq!(r.objetos[0].malha.arestas.len(), 100_000);
    }

    #[test]
    fn o_teto_padrao_deixa_passar_uma_decoracao_de_4_milhoes() {
        let c = Arc::new(cena(&[(true, 4_000_000)]));
        assert!(
            ajustar_ao_teto_de_triangulos(c, TETO_TOTAL_TRIANGULOS)
                .1
                .is_none()
        );
    }

    #[test]
    fn decoracao_de_3_pecas_tira_so_a_mais_pesada_e_a_cor_das_que_ficam_e_a_certa() {
        // Chapa de 50 e decoração com peças de 100, 300 e 200: 650 triângulos, teto 400.
        let mut c = cena(&[(false, 50)]);
        let id = decoracao_de_pecas(
            &mut c,
            "Casa",
            &[("Cortina", 100), ("Planta", 300), ("Tapete", 200)],
        );
        assert_eq!(id, 2);
        let c = Arc::new(c);
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::clone(&c), 400);
        let e = excesso.expect("não cabe");
        assert!(e.omitidos.is_empty());
        assert_eq!(
            e.pecas,
            vec![PecaForaDoDesenho {
                objeto: 2,
                nome_do_objeto: "Casa".into(),
                nome: "Planta".into(),
                triangulos: 300,
            }]
        );
        assert_eq!(e.triangulos_omitidos, 300);
        // A decoração fica com 300 triângulos (100 + 200), e cada um mantém a cor da sua peça.
        let casa = &r.objetos[1];
        assert_eq!(casa.malha.triangulos.len(), 300);
        assert!(casa.malha.cores[..100].iter().all(|cor| cor[0] == 1));
        assert!(casa.malha.cores[100..].iter().all(|cor| cor[0] == 3));
        assert_eq!(
            casa.pecas
                .iter()
                .map(|p| (p.nome.as_str(), p.triangulos.clone()))
                .collect::<Vec<_>>(),
            vec![("Cortina", 0..100), ("Tapete", 100..300)]
        );
        assert_eq!(casa.id, c.objetos[1].id);
        assert_eq!(casa.caixa, c.objetos[1].caixa);
        assert!(casa.instancia.is_none());
        // A chapa não foi tocada; a cena de entrada também não.
        assert_eq!(r.objetos[0].malha.triangulos.len(), 50);
        assert_eq!(c.objetos[1].malha.triangulos.len(), 600);
        assert_eq!(c.objetos[1].pecas.len(), 3);
    }

    #[test]
    fn com_teto_pequeno_todas_as_pecas_saem_e_a_decoracao_vai_inteira_com_a_chapa_por_ultimo() {
        let mut c = cena(&[(false, 50)]);
        decoracao_de_pecas(
            &mut c,
            "Casa",
            &[("Cortina", 100), ("Planta", 300), ("Tapete", 200)],
        );
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), 40);
        let e = excesso.expect("não cabe");
        assert_eq!(e.omitidos, vec![2, 1]);
        assert_eq!(e.nomes, vec!["Casa".to_string(), "obj0".to_string()]);
        assert!(e.pecas.is_empty());
        assert_eq!(e.decoracoes_omitidas, 1);
        assert_eq!(e.triangulos_omitidos, 650);
        assert!(r.objetos.iter().all(|o| o.malha.triangulos.is_empty()));
        assert!(r.objetos[1].pecas.is_empty());
    }

    #[test]
    fn no_empate_sai_a_ultima_peca_e_entre_objetos_iguais_sai_o_primeiro() {
        // Três peças iguais: a última sai.
        let mut c = cena(&[]);
        decoracao_de_pecas(&mut c, "Sofá", &[("A", 200), ("B", 200), ("C", 200)]);
        let (_, e) = ajustar_ao_teto_de_triangulos(Arc::new(c.clone()), 450);
        let e = e.expect("não cabe");
        assert_eq!(e.pecas.len(), 1);
        assert_eq!(e.pecas[0].nome, "C");
        // Duas decorações com peças iguais: a peça do primeiro objeto sai (a última dele).
        let mut c = cena(&[]);
        decoracao_de_pecas(&mut c, "A", &[("a1", 200), ("a2", 200)]);
        decoracao_de_pecas(&mut c, "B", &[("b1", 200), ("b2", 200)]);
        let (_, e) = ajustar_ao_teto_de_triangulos(Arc::new(c), 600);
        let e = e.expect("não cabe");
        assert_eq!(e.pecas.len(), 1);
        assert_eq!(e.pecas[0].objeto, 1);
        assert_eq!(e.pecas[0].nome, "a2");
    }

    #[test]
    fn grupo_interno_com_uma_copia_fora_fica_com_a_outra_e_faixas_certas() {
        // Base (0..10), duas cópias (10..20 e 20..30) e uma peça solta (30..35); teto 25 tira a última cópia.
        let mut c = cena(&[]);
        let id = decoracao_de_pecas(
            &mut c,
            "Estante",
            &[("Base", 10), ("Copia1", 10), ("Copia2", 10), ("Solta", 5)],
        );
        c.objetos[id as usize - 1].grupos_internos = vec![GrupoInterno {
            base: 0..10,
            copias: vec![
                (10..20, Transformacao::identidade()),
                (20..30, Transformacao::identidade()),
            ],
        }];
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), 25);
        assert_eq!(excesso.expect("não cabe").pecas.len(), 1);
        let o = &r.objetos[0];
        assert_eq!(o.malha.triangulos.len(), 25);
        assert_eq!(o.grupos_internos.len(), 1);
        assert_eq!(o.grupos_internos[0].base, 0..10);
        assert_eq!(o.grupos_internos[0].copias.len(), 1);
        assert_eq!(o.grupos_internos[0].copias[0].0, 10..20);
    }

    #[test]
    fn grupo_interno_desloca_as_faixas_quando_uma_peca_maior_antes_da_base_sai() {
        // Peça grande (0..50) antes da base (50..60) e das cópias (60..70, 70..80); teto 30 tira a grande.
        let mut c = cena(&[]);
        let id = decoracao_de_pecas(
            &mut c,
            "Mesa",
            &[("Grande", 50), ("Base", 10), ("Copia1", 10), ("Copia2", 10)],
        );
        c.objetos[id as usize - 1].grupos_internos = vec![GrupoInterno {
            base: 50..60,
            copias: vec![
                (60..70, Transformacao::identidade()),
                (70..80, Transformacao::identidade()),
            ],
        }];
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), 30);
        assert_eq!(excesso.expect("não cabe").pecas[0].nome, "Grande");
        let g = &r.objetos[0].grupos_internos;
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].base, 0..10);
        assert_eq!(
            g[0].copias
                .iter()
                .map(|(f, _)| f.clone())
                .collect::<Vec<_>>(),
            vec![10..20, 20..30]
        );
    }

    #[test]
    fn aresta_so_da_peca_que_saiu_entre_dois_vertices_compartilhados_some() {
        // Peça A (kept): triângulos (0,1,4) e (2,3,5). Peça B (sai): (0,2,6) e (6,7,8).
        // A aresta (0,2) liga dois vértices de A, mas só é lado de B: some. As de A continuam.
        let posicoes = vec![[0.0; 3]; 9];
        let mut c = cena(&[]);
        let malha = MalhaMundo {
            posicoes,
            triangulos: vec![[0, 1, 4], [2, 3, 5], [0, 2, 6], [6, 7, 8]],
            cores: vec![[200, 200, 200, 255]; 4],
            arestas: vec![
                [0, 1],
                [1, 4],
                [4, 0],
                [2, 3],
                [3, 5],
                [5, 2],
                [0, 2],
                [0, 6],
                [2, 6],
                [6, 7],
                [7, 8],
                [8, 6],
            ],
            ..MalhaMundo::default()
        };
        decoracao(&mut c, "Vaso", malha, &[("A", 0..2), ("B", 2..4)]);
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), 2);
        assert_eq!(excesso.expect("não cabe").pecas[0].nome, "B");
        assert_eq!(r.objetos[0].malha.triangulos.len(), 2);
        assert_eq!(
            r.objetos[0].malha.arestas,
            vec![[0, 1], [1, 4], [4, 0], [2, 3], [3, 5], [5, 2]]
        );
    }

    #[test]
    fn aparencias_curtas_ganham_o_padrao_e_as_uvs_seguem_os_triangulos_que_ficam() {
        // Peça A (triângulos 0 e 1, fica), peça B (2 e 3, sai). Aparências só para 3 triângulos.
        let uvs: Vec<[[f32; 2]; 3]> = (0..4).map(|k| [[k as f32, 0.0]; 3]).collect();
        let malha = MalhaMundo {
            posicoes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangulos: vec![[0, 1, 2]; 4],
            cores: vec![[200, 200, 200, 255]; 4],
            aparencias: vec![5, 6, 9],
            uvs,
            ..MalhaMundo::default()
        };
        let mut c = cena(&[]);
        decoracao(&mut c, "Sofá", malha, &[("A", 0..2), ("B", 2..4)]);
        let (r, _) = ajustar_ao_teto_de_triangulos(Arc::new(c), 2);
        let m = &r.objetos[0].malha;
        // A aparência do triângulo 2 (que saiu) não sobe; o 3 (sem entrada) não existe mais.
        assert_eq!(m.aparencias, vec![5, 6]);
        assert_eq!(m.uvs.len(), 2);
        assert_eq!(m.uvs[1][0], [1.0, 0.0]);
    }

    #[test]
    fn pecas_que_nao_cobrem_a_malha_fazem_o_objeto_sair_inteiro() {
        // As faixas (0..2 e 2..3) não cobrem os 4 triângulos: a decoração não se divide.
        let mut c = cena(&[]);
        let id = decoracao(&mut c, "Vaso", malha(4), &[("A", 0..2), ("B", 2..3)]);
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), 1);
        let e = excesso.expect("não cabe");
        assert_eq!(e.omitidos, vec![id]);
        assert!(e.pecas.is_empty());
        assert!(r.objetos[0].malha.triangulos.is_empty());
    }

    /// Malha de quatro triângulos com três vértices cada (a geometria vai triângulo por triângulo): a peça A
    /// é o triângulo 0, a B os triângulos 1 a 3 (B é a mais pesada, então sai primeiro em cada cópia).
    fn malha_de_quatro_triangulos() -> MalhaMundo {
        MalhaMundo {
            posicoes: (0..12u32)
                .map(|k| [f64::from(k) * 10.0, f64::from(k % 3), 1.0])
                .collect(),
            triangulos: (0..4u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect(),
            cores: vec![[200, 200, 200, 255]; 4],
            ..MalhaMundo::default()
        }
    }

    /// Cena com uma base registrada (de quatro triângulos, peças A e B) e uma cópia por transformação.
    fn copias_da_base(transformacoes: &[Transformacao]) -> (CenaVista, IdMalhaBase) {
        let mut c = CenaVista::vazia();
        let base = c.registrar_malha_base(malha_de_quatro_triangulos());
        let pecas: Arc<[PecaDoObjeto]> = vec![
            PecaDoObjeto {
                nome: "A".into(),
                no: 0,
                triangulos: 0..1,
            },
            PecaDoObjeto {
                nome: "B".into(),
                no: 1,
                triangulos: 1..4,
            },
        ]
        .into();
        for (k, t) in transformacoes.iter().enumerate() {
            let id = c.adicionar_instancia_decoracao(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                format!("Sofá {}", k + 1),
                base,
                *t,
            );
            c.objetos[id as usize - 1].pecas = Arc::clone(&pecas);
        }
        (c, base)
    }

    #[test]
    fn copias_cortadas_do_mesmo_jeito_dividem_uma_base_cortada_com_a_mesma_transformacao() {
        let transformacoes = [
            Transformacao::translacao(0.0, 0.0, 0.0),
            Transformacao::translacao(1000.0, 0.0, 0.0),
            Transformacao::translacao(0.0, 2000.0, 0.0),
        ];
        let (c, _) = copias_da_base(&transformacoes);
        let antes = c.malhas_base.len();
        // Doze triângulos em três cópias, teto 3: sai a peça B (três triângulos) de cada uma.
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), 3);
        assert_eq!(excesso.expect("não cabe").pecas.len(), 3);
        assert_eq!(r.malhas_base.len(), antes + 1, "uma base cortada só");
        let nova = antes as IdMalhaBase;
        let base_cortada = &r.malhas_base[nova as usize];
        assert_eq!(base_cortada.triangulos, vec![[0, 1, 2]]);
        for (k, o) in r.objetos.iter().enumerate() {
            let instancia = o
                .instancia
                .expect("a cópia cortada do mesmo jeito aponta para a base nova");
            assert_eq!(instancia.base, nova);
            assert_eq!(instancia.transformacao, transformacoes[k]);
            // Triângulo por triângulo: cada canto do objeto é o canto da base cortada levado pela transformação.
            assert_eq!(o.malha.triangulos.len(), 1);
            for (tri_obj, tri_base) in o.malha.triangulos.iter().zip(&base_cortada.triangulos) {
                for (&v_obj, &v_base) in tri_obj.iter().zip(tri_base) {
                    let previsto =
                        transformacoes[k].aplicar(base_cortada.posicoes[v_base as usize]);
                    let real = o.malha.posicoes[v_obj as usize];
                    for eixo in 0..3 {
                        assert!(
                            (previsto[eixo] - real[eixo]).abs() < 0.001,
                            "cópia {k}: previsto {previsto:?}, no objeto {real:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn copia_cortada_sem_par_fica_sem_instancia_e_as_outras_seguem_na_base_antiga() {
        let transformacoes = [
            Transformacao::translacao(0.0, 0.0, 0.0),
            Transformacao::translacao(1000.0, 0.0, 0.0),
            Transformacao::translacao(0.0, 2000.0, 0.0),
        ];
        let (c, base) = copias_da_base(&transformacoes);
        let antes = c.malhas_base.len();
        // Doze triângulos, teto 9: sai só a peça B da primeira cópia.
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c.clone()), 9);
        let e = excesso.expect("não cabe");
        assert_eq!(e.pecas.len(), 1);
        assert_eq!(e.pecas[0].objeto, 1);
        assert!(r.objetos[0].instancia.is_none());
        assert_eq!(r.malhas_base.len(), antes, "nenhuma base nova");
        for o in &r.objetos[1..] {
            assert_eq!(o.instancia.map(|i| i.base), Some(base));
        }
        assert_eq!(r.objetos[1].malha, c.objetos[1].malha);
    }

    #[test]
    fn instancias_da_mesma_base_so_perdem_a_instancia_onde_tiraram_uma_peca() {
        // Duas cópias de uma base registrada (oito triângulos); teto 5 tira só a peça B da primeira.
        let transformacoes = [
            Transformacao::translacao(0.0, 0.0, 0.0),
            Transformacao::translacao(1000.0, 0.0, 0.0),
        ];
        let (c, base) = copias_da_base(&transformacoes);
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c.clone()), 5);
        assert_eq!(excesso.expect("não cabe").pecas[0].objeto, 1);
        assert!(r.objetos[0].instancia.is_none());
        assert_eq!(r.objetos[0].malha.triangulos.len(), 1);
        assert_eq!(r.objetos[1].instancia.map(|i| i.base), Some(base));
        assert_eq!(r.objetos[1].malha, c.objetos[1].malha);
        assert_eq!(r.malhas_base.len(), 1);
    }

    #[test]
    fn a_mensagem_diz_quanto_a_cena_tem_quanto_cabe_e_o_que_ficou_de_fora_pelo_nome() {
        let e = ExcessoDeMalha {
            triangulos: 3_200_000,
            limite_de_triangulos: 2_796_202,
            omitidos: vec![5, 9],
            nomes: vec!["Escultura da sala".into(), "Sofá importado".into()],
            triangulos_omitidos: 1_300_000,
            decoracoes_omitidas: 2,
            pecas: Vec::new(),
        };
        let t = e.to_string();
        assert_eq!(
            t,
            "A cena tem 3,2 milhões de triângulos, acima do que o desenho aceita \
             (2,8 milhões de triângulos). Ficaram de fora do desenho: Escultura da sala e Sofá \
             importado (1,3 milhão de triângulos no total). Oculte ou troque as decorações \
             mais pesadas para ver a cena inteira."
        );
        // O resumo é a mesma frase sem o conselho final (a prévia da importação usa só ele).
        assert!(!e.resumo().contains("Oculte"));
        assert_eq!(
            t,
            format!(
                "{} Oculte ou troque as decorações mais pesadas para ver a cena inteira.",
                e.resumo()
            )
        );
        // Uma só: singular e a contagem dela.
        let um = ExcessoDeMalha {
            triangulos: 2_893_908,
            limite_de_triangulos: 2_796_202,
            omitidos: vec![5],
            nomes: vec!["Escultura da sala".into()],
            triangulos_omitidos: 241_000,
            decoracoes_omitidas: 1,
            pecas: Vec::new(),
        };
        let t = um.to_string();
        assert!(
            t.contains("Ficou de fora do desenho: Escultura da sala (241 mil triângulos)."),
            "{t}"
        );
        assert!(t.contains("2,9 milhões de triângulos"), "{t}");
        // Objetos que não são decorações (último caso): o texto não diz "decorações".
        let chapa = ExcessoDeMalha {
            decoracoes_omitidas: 0,
            ..um.clone()
        };
        assert!(chapa.to_string().contains("os objetos mais pesados"));
        // Sem nomes (aviso montado sem eles): só a contagem.
        let sem = ExcessoDeMalha {
            nomes: Vec::new(),
            omitidos: vec![1, 2],
            decoracoes_omitidas: 2,
            ..um
        };
        assert!(sem.to_string().contains("2 objetos não são desenhados"));
    }

    #[test]
    fn a_mensagem_com_pecas_conta_as_pecas_e_pede_a_virgula() {
        // Duas peças de Casa: a contagem final vem com vírgula e "no total".
        let e = ExcessoDeMalha {
            triangulos: 9_700_000,
            limite_de_triangulos: 8_000_000,
            omitidos: Vec::new(),
            nomes: Vec::new(),
            triangulos_omitidos: 1_800_000,
            decoracoes_omitidas: 0,
            pecas: vec![
                PecaForaDoDesenho {
                    objeto: 3,
                    nome_do_objeto: "Casa".into(),
                    nome: "Cortina".into(),
                    triangulos: 900_000,
                },
                PecaForaDoDesenho {
                    objeto: 3,
                    nome_do_objeto: "Casa".into(),
                    nome: "Planta".into(),
                    triangulos: 900_000,
                },
            ],
        };
        assert_eq!(
            e.to_string(),
            "A cena tem 9,7 milhões de triângulos, acima do que o desenho aceita \
             (8 milhões de triângulos). Ficaram de fora do desenho: 2 peças de Casa \
             (Cortina e Planta), 1,8 milhão de triângulos no total. Oculte ou troque as \
             decorações mais pesadas para ver a cena inteira."
        );
        // Uma peça só: singular, sem "no total".
        let uma = ExcessoDeMalha {
            triangulos: 2_000_000,
            limite_de_triangulos: 1_000_000,
            omitidos: Vec::new(),
            nomes: Vec::new(),
            triangulos_omitidos: 1_200_000,
            decoracoes_omitidas: 0,
            pecas: vec![PecaForaDoDesenho {
                objeto: 3,
                nome_do_objeto: "Casa".into(),
                nome: "Cortina".into(),
                triangulos: 1_200_000,
            }],
        };
        assert!(
            uma.to_string().contains(
                "Ficou de fora do desenho: 1 peça de Casa (Cortina), 1,2 milhão de triângulos."
            ),
            "{uma}"
        );
    }

    #[test]
    fn a_lista_de_pecas_cita_ate_tres_nomes_sem_repetir_e_conta_o_resto_em_pecas() {
        let peca = |nome: &str| PecaForaDoDesenho {
            objeto: 3,
            nome_do_objeto: "Casa".into(),
            nome: nome.into(),
            triangulos: 100_000,
        };
        // 12 peças: três nomes (uma peça cada) e nove sem nome.
        let mut pecas: Vec<PecaForaDoDesenho> = ["Cortina", "Planta", "Tapete"].map(peca).into();
        pecas.extend((0..9).map(|_| peca("")));
        let e = ExcessoDeMalha {
            triangulos: 9_000_000,
            limite_de_triangulos: 8_000_000,
            omitidos: Vec::new(),
            nomes: Vec::new(),
            triangulos_omitidos: 1_200_000,
            decoracoes_omitidas: 0,
            pecas,
        };
        assert!(
            e.resumo().contains(
                "12 peças de Casa (Cortina, Planta, Tapete e mais 9), 1,2 milhão de triângulos no total."
            ),
            "{}",
            e.resumo()
        );
        // Nomes repetidos e vazios: o repetido não conta de novo, e as peças sem o nome citado são "mais".
        let mut pecas = vec![
            peca("Cortina"),
            peca("Planta"),
            peca("Cortina"),
            peca("Tapete"),
        ];
        pecas.push(peca("Vaso"));
        pecas.extend((0..7).map(|_| peca("")));
        let repetido = ExcessoDeMalha { pecas, ..e.clone() };
        assert!(
            repetido
                .resumo()
                .contains("12 peças de Casa (Cortina, Planta, Tapete e mais 8)"),
            "{}",
            repetido.resumo()
        );
        // Sem nenhum nome: a frase não tem parêntese.
        let sem_nome = ExcessoDeMalha {
            pecas: vec![peca(""), peca("")],
            ..e
        };
        assert!(
            sem_nome
                .resumo()
                .contains("Ficaram de fora do desenho: 2 peças de Casa, "),
            "{}",
            sem_nome.resumo()
        );
    }

    #[test]
    fn um_grupo_com_quase_50_mil_copias_acha_cada_faixa_e_so_perde_a_peca_que_sai() {
        // Base e 49.999 cópias de 1 triângulo (um grupo só), e uma peça de 10 triângulos no fim. Teto 50.000:
        // sai só a de 10, e o grupo fica com as 49.999 cópias (a busca por faixa não pode ser quadrática).
        let n_copias = 49_999u32;
        let mut c = cena(&[]);
        let mut pecas: Vec<(&str, Range<u32>)> = (0..=n_copias).map(|k| ("", k..k + 1)).collect();
        let inicio_grande = n_copias + 1;
        pecas.push(("Grande", inicio_grande..inicio_grande + 10));
        let cores = vec![[1u8, 1, 1, 255]; (inicio_grande + 10) as usize];
        let id = decoracao(&mut c, "Estante", malha_colorida(&cores), &pecas);
        c.objetos[id as usize - 1].grupos_internos = vec![GrupoInterno {
            base: 0..1,
            copias: (1..=n_copias)
                .map(|k| (k..k + 1, Transformacao::identidade()))
                .collect(),
        }];
        let (r, excesso) = ajustar_ao_teto_de_triangulos(Arc::new(c), u64::from(inicio_grande));
        let e = excesso.expect("não cabe");
        assert_eq!(e.pecas.len(), 1);
        assert_eq!(e.pecas[0].nome, "Grande");
        let o = &r.objetos[0];
        assert_eq!(o.malha.triangulos.len(), 50_000);
        assert_eq!(o.grupos_internos.len(), 1);
        assert_eq!(o.grupos_internos[0].base, 0..1);
        assert_eq!(o.grupos_internos[0].copias.len(), 49_999);
    }

    #[test]
    fn com_quatro_objetos_inteiros_e_um_com_pecas_a_lista_corta_em_tres_e_conta_o_resto() {
        let e = ExcessoDeMalha {
            triangulos: 9_000_000,
            limite_de_triangulos: 8_000_000,
            omitidos: vec![1, 2, 3, 4],
            nomes: vec!["A".into(), "B".into(), "C".into(), "D".into()],
            triangulos_omitidos: 2_000_000,
            decoracoes_omitidas: 4,
            pecas: vec![
                PecaForaDoDesenho {
                    objeto: 5,
                    nome_do_objeto: "Casa".into(),
                    nome: "Cortina".into(),
                    triangulos: 1_000_000,
                },
                PecaForaDoDesenho {
                    objeto: 5,
                    nome_do_objeto: "Casa".into(),
                    nome: "Planta".into(),
                    triangulos: 1_000_000,
                },
            ],
        };
        // Cinco itens (quatro objetos e um item de peças): cita três e conta dois.
        assert!(
            e.resumo().contains(
                "Ficaram de fora do desenho: A, B, C e mais 2, 2 milhões de triângulos no total."
            ),
            "{}",
            e.resumo()
        );
    }

    #[test]
    fn peca_de_objeto_sem_nome_diz_modelo_sem_nome() {
        let peca = |nome: &str| PecaForaDoDesenho {
            objeto: 3,
            nome_do_objeto: "  ".into(),
            nome: nome.into(),
            triangulos: 1_200_000,
        };
        let duas = ExcessoDeMalha {
            triangulos: 9_000_000,
            limite_de_triangulos: 8_000_000,
            omitidos: Vec::new(),
            nomes: Vec::new(),
            triangulos_omitidos: 2_400_000,
            decoracoes_omitidas: 0,
            pecas: vec![peca("Cortina"), peca("Planta")],
        };
        assert!(
            duas.resumo().contains(
                "Ficaram de fora do desenho: 2 peças de um modelo sem nome (Cortina e Planta)"
            ),
            "{}",
            duas.resumo()
        );
        let uma = ExcessoDeMalha {
            pecas: vec![peca("Cortina")],
            ..duas
        };
        assert!(
            uma.resumo()
                .contains("Ficou de fora do desenho: 1 peça de um modelo sem nome (Cortina), "),
            "{}",
            uma.resumo()
        );
    }

    #[test]
    fn a_lista_de_nomes_cita_ate_tres_e_conta_o_resto() {
        let nomes = |n: usize| (1..=n).map(|i| format!("N{i}")).collect::<Vec<_>>();
        assert_eq!(lista_de_nomes(&nomes(1)), "N1");
        assert_eq!(lista_de_nomes(&nomes(2)), "N1 e N2");
        assert_eq!(lista_de_nomes(&nomes(3)), "N1, N2 e N3");
        assert_eq!(lista_de_nomes(&nomes(4)), "N1, N2, N3 e mais 1");
        assert_eq!(lista_de_nomes(&nomes(7)), "N1, N2, N3 e mais 4");
    }

    #[test]
    fn triangulos_em_portugues() {
        assert_eq!(triangulos_em_texto(0), "0 triângulos");
        assert_eq!(triangulos_em_texto(1), "1 triângulo");
        assert_eq!(triangulos_em_texto(900), "900 triângulos");
        // Sem "de" antes de "mil"; com "de" depois de "milhão".
        assert_eq!(triangulos_em_texto(43_690), "44 mil triângulos");
        assert_eq!(triangulos_em_texto(241_000), "241 mil triângulos");
        assert_eq!(triangulos_em_texto(241_300), "241 mil triângulos");
        assert_eq!(triangulos_em_texto(999_499), "999 mil triângulos");
        // 1 milhão e 1,x milhão no singular; de 2 em diante, no plural.
        assert_eq!(triangulos_em_texto(999_500), "1 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_000_000), "1 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_300_000), "1,3 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_940_000), "1,9 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_960_000), "2 milhões de triângulos");
        assert_eq!(triangulos_em_texto(2_000_000), "2 milhões de triângulos");
        assert_eq!(triangulos_em_texto(2_796_202), "2,8 milhões de triângulos");
        assert_eq!(triangulos_em_texto(2_893_908), "2,9 milhões de triângulos");
        assert_eq!(triangulos_em_texto(4_000_000), "4 milhões de triângulos");
    }

    #[test]
    fn os_nomes_dos_omitidos_vem_da_cena() {
        let c = Arc::new(cena(&[(false, 100), (true, 300), (true, 150)]));
        let (_, e) = ajustar_ao_teto_de_triangulos(c, 420);
        assert_eq!(e.expect("não cabe").nomes, vec!["obj1".to_string()]);
    }

    #[test]
    fn a_escolha_pura_tira_so_o_necessario_e_nada_quando_cabe() {
        let entradas = vec![
            EntradaDoTeto {
                e_decoracao: false,
                triangulos: 50,
                pecas: Vec::new(),
            },
            EntradaDoTeto {
                e_decoracao: true,
                triangulos: 600,
                pecas: vec![100, 300, 200],
            },
        ];
        assert!(escolher_fora_do_desenho(&entradas, 650).is_empty());
        assert_eq!(
            escolher_fora_do_desenho(&entradas, 400),
            vec![ForaDoDesenho {
                objeto: 1,
                peca: Some(1),
                triangulos: 300,
            }]
        );
    }
}
