//! Cálculo puro do peso do projeto ("Peso do projeto", etapa Q8a) e ações sobre blocos pesados.
//!
//! Responde de forma determinística (sem relógio, com cache por geração do histórico da sessão):
//! - quanto o arquivo `.axarq` deve ocupar (`bytes_do_arquivo_estimado`, sem compressão);
//! - quantos triângulos a cena desenha contra [`TETO_TOTAL_TRIANGULOS`] (8 milhões);
//! - quanto cada bloco importado (agrupado por recurso, com contagem de cópias) e os móveis
//!   (`"Móveis (N chapas)"`) pesam em triângulos, malha e texturas;
//! - quais blocos e quantas peças de decoração ficaram de fora do desenho por excesso de triângulos,
//!   pela mesma escolha de [`vista3d::limite_de_malha::escolher_fora_do_desenho`] que a vista 3D usa.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use importador::cena::Cena as CenaImportada;
use importador::recursos::SemRecursos;
use importador::{Formato, Opcoes};
use inspecao::{Achado, Codigo, Correcao, Gravidade, Laudo, RegrasDeInspecao, ResumoDoLaudo};
use modelo::{ChaveDoLaudo, Id, ObjetoMalha, ParteDaMalha, Projeto, Recurso};
use vista3d::limite_de_malha::{EntradaDoTeto, escolher_fora_do_desenho};
use vista3d::{
    CenaVista, ChaveCena, ReferenciaObjeto, partes_em_quarentena_validas, partes_ocultas_validas,
};

use crate::importacao::Importacao;
use crate::recurso_arquivo::hash_sha256;
use crate::selecao::Item;
use crate::sessao::{ArquivosDoRecurso, ErroQuarentena, Sessao};

/// Teto total de triângulos desenhados de uma vez (8 milhões), idêntico ao de
/// [`vista3d::limite_de_malha::TETO_TOTAL_TRIANGULOS`].
pub const TETO_TOTAL_TRIANGULOS: u64 = vista3d::limite_de_malha::TETO_TOTAL_TRIANGULOS;

/// Quantidade inicial de blocos mostrados na lista antes de clicar em "Mostrar todos".
pub const LIMITE_INICIAL_LISTA: usize = 10;

/// Faixa do orçamento de triângulos do projeto para a barra de progresso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaixaDePeso {
    /// Até 75% do teto total de triângulos.
    Normal,
    /// Acima de 75% e até 100% do teto total de triângulos (barra amarela).
    Atencao,
    /// Acima de 100% do teto total de triângulos (barra vermelha).
    Excesso,
}

/// Linha única consolidada para as chapas dos móveis do projeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PesoDosMoveis {
    /// Quantidade de chapas existentes no projeto.
    pub quantidade_chapas: usize,
    /// Total de triângulos das chapas desenhadas.
    pub triangulos: u64,
    /// Rótulo pronto para exibição (`"Móveis (N chapas)"` ou `"Móveis (1 chapa)"`).
    pub rotulo: String,
}

/// Peso consolidado de um grupo de blocos importados que compartilham o mesmo recurso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PesoDoBloco {
    /// Recurso compartilhado pelas cópias deste grupo.
    pub recurso: Id<Recurso>,
    /// Identificadores das cópias ([`ObjetoMalha`]) pertencentes a este grupo, em ordem estável.
    pub objetos: Vec<Id<ObjetoMalha>>,
    /// Nome de exibição do grupo (nome da primeira cópia em ordem determinística).
    pub nome: String,
    /// Quantidade de cópias deste mesmo recurso no projeto.
    pub copias: usize,
    /// Total de triângulos desenhados (soma das cópias, após partes ocultas e em quarentena).
    pub triangulos: u64,
    /// Tamanho do arquivo da malha/recurso no `.axarq` (contado uma única vez por recurso).
    pub bytes_malha: u64,
    /// Soma dos bytes das texturas codificadas usadas pela cena deste recurso (uma única vez).
    pub bytes_textura: u64,
    /// `true` quando ao menos uma cópia ficou de fora do desenho inteira por excesso de triângulos
    /// (como em [`vista3d::limite_de_malha::ExcessoDeMalha::omitidos`]).
    pub fora_do_desenho: bool,
    /// Quantas cópias deste grupo ficaram de fora do desenho inteiras por excesso.
    pub copias_fora_do_desenho: usize,
    /// Quantas peças de decoração saíram do desenho nas cópias que continuam aparecendo em parte
    /// (ver [`PesoDoBloco::aviso_do_desenho`]).
    pub pecas_fora_do_desenho: usize,
    /// `true` quando ao menos uma cópia está em quarentena (inteira ou parcial).
    pub em_quarentena: bool,
    /// `true` quando o recurso possui textura acima do limite de redução (B11 / 2048 px).
    pub tem_textura_reduzivel: bool,
}

impl PesoDoBloco {
    /// Mensagem padrão exibida em vermelho na linha de um bloco fora do desenho.
    pub const AVISO_FORA_DO_DESENHO: &'static str =
        "Não aparece na vista: o projeto passou do limite de triângulos";

    /// Mensagem da linha de um bloco que aparece em parte: algumas peças dele ficaram de fora.
    pub const AVISO_PARTE_FORA_DO_DESENHO: &'static str =
        "Parte não aparece na vista: o projeto passou do limite de triângulos";

    /// O aviso da linha do bloco: `AVISO_FORA_DO_DESENHO` se alguma cópia saiu inteira; senão
    /// `AVISO_PARTE_FORA_DO_DESENHO` se saiu alguma peça; senão `None`.
    pub fn aviso_do_desenho(&self) -> Option<&'static str> {
        if self.fora_do_desenho {
            Some(Self::AVISO_FORA_DO_DESENHO)
        } else if self.pecas_fora_do_desenho > 0 {
            Some(Self::AVISO_PARTE_FORA_DO_DESENHO)
        } else {
            None
        }
    }
}

/// Resultado completo do cálculo de peso do projeto.
#[derive(Clone, Debug, PartialEq)]
pub struct PesoDoProjeto {
    /// Geração do histórico do projeto usada no cálculo (`sessao.versao_do_projeto()`).
    pub geracao: u64,
    /// Tamanho estimado do `.axarq` em bytes (recursos citados sem duplicação + JSON do projeto,
    /// sem compressão).
    pub bytes_do_arquivo_estimado: u64,
    /// Parcela correspondente aos recursos citados (sem duplicar recursos compartilhados).
    pub bytes_recursos: u64,
    /// Parcela correspondente ao JSON do projeto e laudos citados (sem compressão).
    pub bytes_json: u64,
    /// Total de triângulos desenhados na cena (chapas, ferragens e blocos importados).
    pub total_triangulos: u64,
    /// Teto total de triângulos usado na comparação ([`TETO_TOTAL_TRIANGULOS`]).
    pub teto_triangulos: u64,
    /// Percentual de uso do teto (`0.0` a `100.0+`).
    pub percentual_do_teto: f64,
    /// Faixa de cor da barra (normal, amarela > 75%, vermelha > 100%).
    pub faixa: FaixaDePeso,
    /// Linha consolidada das chapas dos móveis.
    pub moveis: PesoDosMoveis,
    /// Blocos importados agrupados por recurso, ordenados do mais pesado para o mais leve.
    pub blocos: Vec<PesoDoBloco>,
    /// Total de instâncias de blocos ([`ObjetoMalha`]) que ficaram de fora do desenho inteiras por excesso.
    pub blocos_fora_do_desenho: usize,
    /// Total de peças de decoração que saíram do desenho, nas cópias que continuam aparecendo em parte.
    pub pecas_fora_do_desenho: usize,
    /// Identificadores exatos dos objetos de malha fora do desenho, na mesma ordem de
    /// [`vista3d::ExcessoDeMalha::omitidos`].
    pub objetos_fora_do_desenho: Vec<Id<ObjetoMalha>>,
    /// Quantos originais guardados o projeto tem: recursos citados só por `recurso_original` de
    /// alguma malha, com bytes na sessão (ver [`originais_guardados`]). Já entram em `bytes_recursos`.
    pub originais_guardados: usize,
    /// Bytes desses originais guardados (contados uma vez por recurso, já dentro de `bytes_recursos`).
    pub bytes_originais: u64,
}

impl PesoDoProjeto {
    /// Cabeçalho principal da tela: `"Projeto: cerca de X MB · Y milhões de triângulos de 8"`.
    pub fn texto_resumo_topo(&self) -> String {
        let mb = formatar_mb(self.bytes_do_arquivo_estimado);
        let milhoes = formatar_milhoes(self.total_triangulos);
        let teto_m = self.teto_triangulos / 1_000_000;
        format!("Projeto: cerca de {mb} MB · {milhoes} milhões de triângulos de {teto_m}")
    }

    /// Aviso persistente da barra de status quando há blocos ou peças fora do desenho por excesso.
    /// Retorna `None` quando nada ficou de fora.
    pub fn texto_aviso_status(&self) -> Option<String> {
        texto_do_aviso(self.blocos_fora_do_desenho, self.pecas_fora_do_desenho)
    }

    /// Linha da tela sobre os originais guardados (`recurso_original` que o programa não usa mais).
    /// Retorna `None` quando não há nenhum.
    pub fn texto_originais(&self) -> Option<String> {
        let mb = formatar_mb(self.bytes_originais);
        match self.originais_guardados {
            0 => None,
            1 => Some(format!(
                "1 arquivo original guardado: cerca de {mb} MB. O programa não usa mais; a Faxina tira."
            )),
            n => Some(format!(
                "{n} arquivos originais guardados: cerca de {mb} MB. O programa não usa mais; a Faxina tira."
            )),
        }
    }
}

/// O que sai do desenho, em texto: `1 bloco`, `12 peças de blocos importados` ou
/// `1 bloco e 12 peças de blocos importados`. `None` quando nada sai.
fn texto_de_quem_some(blocos: usize, pecas: usize) -> Option<String> {
    let texto_blocos = match blocos {
        0 => None,
        1 => Some("1 bloco".to_owned()),
        n => Some(format!("{n} blocos")),
    };
    let texto_pecas = match pecas {
        0 => None,
        1 => Some("1 peça de bloco importado".to_owned()),
        n => Some(format!("{n} peças de blocos importados")),
    };
    match (texto_blocos, texto_pecas) {
        (None, None) => None,
        (Some(b), None) => Some(b),
        (None, Some(p)) => Some(p),
        (Some(b), Some(p)) => Some(format!("{b} e {p}")),
    }
}

/// Texto da barra de status para `blocos` inteiros fora e `pecas` fora: só blocos, só peças, os dois
/// (`1 bloco e 12 peças não aparecem: ...`), ou `None` quando nada saiu.
fn texto_do_aviso(blocos: usize, pecas: usize) -> Option<String> {
    const FIM: &str = ": projeto pesado demais";
    let quem = texto_de_quem_some(blocos, pecas)?;
    let verbo = if blocos + pecas == 1 {
        "não aparece"
    } else {
        "não aparecem"
    };
    Some(format!("{quem} {verbo}{FIM}"))
}

/// Como o projeto fica diante do teto do desenho se uma cena importada entrar no lugar de `troca` (ou
/// entrar como bloco novo, com `troca` vazio). Só existe quando o projeto passa do teto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrevisaoDoTeto {
    /// Triângulos que a cena desenharia com a importação.
    pub triangulos: u64,
    /// O teto do desenho ([`TETO_TOTAL_TRIANGULOS`]).
    pub teto: u64,
    /// Blocos importados (decorações) que sairiam inteiros do desenho, a importação incluída.
    pub blocos_fora: usize,
    /// Peças que sairiam das decorações que continuam aparecendo em parte.
    pub pecas_fora: usize,
}

impl PrevisaoDoTeto {
    /// O que sai do desenho, em texto (`12 peças de blocos importados`, `1 bloco`, `1 bloco e 12 peças de
    /// blocos importados`). Vazio quando nada sai.
    pub fn texto_do_que_some(&self) -> String {
        texto_de_quem_some(self.blocos_fora, self.pecas_fora).unwrap_or_default()
    }
}

/// A previsão de [`PrevisaoDoTeto`] para confirmar `importacao` na `sessao`: a cena de hoje, sem o bloco
/// `troca` (que a importação substitui), mais a importação como uma decoração nova no fim. `None` quando a
/// soma cabe no teto (exatamente no teto também cabe).
///
/// Segue a mesma regra da confirmação: um bloco com código de quarentena entra isolado inteiro (não soma
/// nada), e as partes em quarentena não aparecem no desenho.
pub fn previsao_do_teto_ao_importar(
    sessao: &Sessao,
    importacao: &Importacao,
    troca: Option<Id<ObjetoMalha>>,
) -> Option<PrevisaoDoTeto> {
    previsao_do_teto_ao_importar_com_teto(sessao, importacao, troca, TETO_TOTAL_TRIANGULOS)
}

/// Gancho dos testes: a mesma previsão de [`previsao_do_teto_ao_importar`], com outro `teto`.
#[doc(hidden)]
pub fn previsao_do_teto_ao_importar_com_teto(
    sessao: &Sessao,
    importacao: &Importacao,
    troca: Option<Id<ObjetoMalha>>,
    teto: u64,
) -> Option<PrevisaoDoTeto> {
    let isolado_inteiro = !importacao.quarentena_codigos().is_empty();
    previsao_do_teto_com_partes(
        sessao,
        importacao.cena(),
        isolado_inteiro,
        importacao.partes_em_quarentena(),
        teto,
        troca,
    )
}

/// O mesmo cálculo de [`previsao_do_teto_ao_importar`] a partir da cena e das partes isoladas, sem a
/// importação inteira. `isolado_inteiro` tira a entrada nova da conta (o bloco entra isolado); cada parte em
/// `partes_isoladas` fica de fora do desenho da entrada nova. `teto` é o teto do desenho (o de
/// [`TETO_TOTAL_TRIANGULOS`] na vista); só os testes usam outro. Sem nada para desenhar (bloco isolado
/// inteiro, ou sem triângulo fora das partes isoladas), a previsão é `None`: o arquivo não soma nada.
pub fn previsao_do_teto_com_partes(
    sessao: &Sessao,
    importada: &CenaImportada,
    isolado_inteiro: bool,
    partes_isoladas: &[ParteDaMalha],
    teto: u64,
    troca: Option<Id<ObjetoMalha>>,
) -> Option<PrevisaoDoTeto> {
    // Um bloco que entra isolado inteiro não desenha nada: não há o que avisar.
    if isolado_inteiro {
        return None;
    }
    let (_, _, atuais, _) = coletar_triangulos_da_cena(sessao);
    let mut entradas: Vec<EntradaCena> = atuais
        .into_iter()
        .filter(|e| troca.is_none() || e.malha != troca)
        .collect();
    let (nos_ocultos, corpos_ocultos) = ocultos_das_partes(partes_isoladas);
    let pecas = contar_pecas_dos_nos(importada, &nos_ocultos, &corpos_ocultos);
    // Se a importação não desenha nenhum triângulo, ela não soma nada e não há o que avisar.
    let novos: u64 = pecas.iter().sum();
    if novos == 0 {
        return None;
    }
    entradas.push(EntradaCena {
        e_decoracao: true,
        triangulos: novos,
        malha: None,
        pecas,
    });
    let total: u64 = entradas.iter().map(|e| e.triangulos).sum();
    if total <= teto {
        return None;
    }
    let fora = calcular_fora_por_indice(&entradas, teto);
    Some(PrevisaoDoTeto {
        triangulos: total,
        teto,
        blocos_fora: fora
            .inteiros
            .iter()
            .filter(|&&i| entradas[i].e_decoracao)
            .count(),
        pecas_fora: fora.pecas.values().sum(),
    })
}

/// Os nós e corpos ocultos (o nó inteiro, ou só o corpo) de `partes`, do jeito que `contar_pecas_dos_nos` pede.
fn ocultos_das_partes(partes: &[ParteDaMalha]) -> (HashSet<usize>, HashMap<usize, HashSet<usize>>) {
    let mut nos = HashSet::new();
    let mut corpos: HashMap<usize, HashSet<usize>> = HashMap::new();
    for parte in partes {
        match parte.corpo {
            None => {
                nos.insert(parte.no);
            }
            Some(c) => {
                corpos.entry(parte.no).or_default().insert(c);
            }
        }
    }
    (nos, corpos)
}

/// Resultado da ação [`Sessao::reduzir_texturas_do_bloco`] / [`Sessao::reduzir_texturas_do_recurso`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultadoReducaoTexturas {
    /// Novo recurso GLB limpo criado (ou reutilizado por hash).
    pub novo_recurso: Id<Recurso>,
    /// Quantidade de texturas efetivamente reduzidas pela correção B11.
    pub texturas_reduzidas: u64,
    /// Quantidade de cópias ([`ObjetoMalha`]) atualizadas para o novo recurso.
    pub copias_atualizadas: usize,
    /// Bytes de textura codificada antes da redução.
    pub bytes_textura_antes: u64,
    /// Bytes de textura codificada depois da redução.
    pub bytes_textura_depois: u64,
}

/// Calcula (ou recupera do cache por geração do histórico) o peso atual do projeto na `sessao`.
///
/// Função pura e determinística: não lê relógio, não usa aleatoriedade e não altera o projeto.
pub fn peso_do_projeto(sessao: &Sessao) -> PesoDoProjeto {
    let chave = sessao.chave_cache_peso();
    if let Some(em_cache) = sessao.obter_peso_em_cache(chave) {
        return (*em_cache).clone();
    }
    let calculado = calcular_peso_do_projeto(sessao, TETO_TOTAL_TRIANGULOS);
    sessao.guardar_peso_em_cache(chave, Arc::new(calculado.clone()));
    calculado
}

/// Gancho dos testes: a mesma conta de [`peso_do_projeto`], com outro `teto` (os testes usam um teto mil
/// vezes menor para montar cenas pequenas). Não usa nem grava o cache do peso.
#[doc(hidden)]
pub fn peso_do_projeto_com_teto(sessao: &Sessao, teto: u64) -> PesoDoProjeto {
    calcular_peso_do_projeto(sessao, teto)
}

/// Executa o cálculo completo do peso do projeto sem usar o cache, com o `teto` do desenho.
fn calcular_peso_do_projeto(sessao: &Sessao, teto: u64) -> PesoDoProjeto {
    let projeto = sessao.projeto();
    let importadas = sessao.cenas_importadas();

    // 1. Estimativa de tamanho do .axarq: recursos citados (sem duplicar) + JSON do projeto + laudos citados.
    let bytes_recursos = calcular_bytes_recursos_citados(sessao);
    let bytes_json = calcular_bytes_json_e_laudos(sessao);
    let bytes_do_arquivo_estimado = bytes_recursos.saturating_add(bytes_json);
    let originais = originais_guardados(sessao);
    let originais_guardados_total = originais.len();
    let bytes_originais = originais
        .values()
        .fold(0u64, |acc, bytes| acc.saturating_add(*bytes));

    // 2. Contagem de triângulos de chapas, ferragens e decorações em ordem idêntica à CenaVista.
    let (quantidade_chapas, triangulos_chapas, entradas_cena, triangulos_por_malha) =
        coletar_triangulos_da_cena(sessao);

    let total_triangulos: u64 = entradas_cena.iter().map(|e| e.triangulos).sum();

    // 3. Quais ficam de fora pelo teto de 8 milhões, pela mesma escolha da vista 3D: as decorações que
    // saem inteiras, e quantas peças saíram das que continuam aparecendo em parte.
    let fora = calcular_fora_do_desenho(&entradas_cena, teto);
    let objetos_fora_do_desenho = fora.inteiros;
    let pecas_fora_por_objeto = fora.pecas;
    let fora_set: HashSet<Id<ObjetoMalha>> = objetos_fora_do_desenho.iter().copied().collect();
    let blocos_fora_do_desenho = objetos_fora_do_desenho.len();
    let mut pecas_fora_total = 0usize;

    // 4. Agrupa os ObjetoMalha por recurso compartilhado (ordem determinística via BTreeMap).
    let mut grupos: BTreeMap<Id<Recurso>, Vec<(Id<ObjetoMalha>, &ObjetoMalha)>> = BTreeMap::new();
    for (id, objeto) in projeto.malhas().iter() {
        grupos.entry(objeto.recurso).or_default().push((id, objeto));
    }

    let regras = RegrasDeInspecao::padrao();
    let mut blocos = Vec::with_capacity(grupos.len());
    for (id_recurso, lista) in grupos {
        let nome = lista
            .first()
            .map(|(_, o)| o.nome.clone())
            .unwrap_or_default();
        let copias = lista.len();
        let mut objetos = Vec::with_capacity(copias);
        let mut triangulos = 0u64;
        let mut copias_fora_do_desenho = 0usize;
        let mut pecas_fora_bloco = 0usize;
        let mut em_quarentena = false;
        let mut cena_representativa: Option<&CenaImportada> = None;

        for (id_obj, obj) in lista {
            objetos.push(id_obj);
            triangulos =
                triangulos.saturating_add(triangulos_por_malha.get(&id_obj).copied().unwrap_or(0));
            if fora_set.contains(&id_obj) {
                copias_fora_do_desenho += 1;
            }
            pecas_fora_bloco += pecas_fora_por_objeto.get(&id_obj).copied().unwrap_or(0);
            if (obj.quarentena.is_some() && !obj.liberado_pela_pessoa)
                || !obj.partes_em_quarentena.is_empty()
            {
                em_quarentena = true;
            }
            if cena_representativa.is_none() {
                cena_representativa = importadas.get(&ChaveCena::do_objeto(obj)).map(Arc::as_ref);
            }
        }

        let bytes_malha = tamanho_do_recurso_na_sessao(sessao, id_recurso);
        let (bytes_textura, tem_textura_reduzivel) = match cena_representativa {
            Some(cena) => inspecionar_texturas_da_cena(cena, &regras),
            None => (0, false),
        };

        pecas_fora_total += pecas_fora_bloco;
        blocos.push(PesoDoBloco {
            recurso: id_recurso,
            objetos,
            nome,
            copias,
            triangulos,
            bytes_malha,
            bytes_textura,
            fora_do_desenho: copias_fora_do_desenho > 0,
            copias_fora_do_desenho,
            pecas_fora_do_desenho: pecas_fora_bloco,
            em_quarentena,
            tem_textura_reduzivel,
        });
    }

    // Ordenação determinística do mais pesado para o mais leve.
    blocos.sort_by(|a, b| {
        b.triangulos
            .cmp(&a.triangulos)
            .then_with(|| b.bytes_malha.cmp(&a.bytes_malha))
            .then_with(|| b.bytes_textura.cmp(&a.bytes_textura))
            .then_with(|| a.nome.cmp(&b.nome))
            .then_with(|| a.recurso.cmp(&b.recurso))
    });

    let faixa = classificar_faixa(total_triangulos, teto);
    let percentual_do_teto = if teto > 0 {
        (total_triangulos as f64 / teto as f64) * 100.0
    } else {
        0.0
    };

    let rotulo_moveis = if quantidade_chapas == 1 {
        "Móveis (1 chapa)".to_owned()
    } else {
        format!("Móveis ({quantidade_chapas} chapas)")
    };

    PesoDoProjeto {
        geracao: sessao.versao_do_projeto(),
        bytes_do_arquivo_estimado,
        bytes_recursos,
        bytes_json,
        total_triangulos,
        teto_triangulos: teto,
        percentual_do_teto,
        faixa,
        moveis: PesoDosMoveis {
            quantidade_chapas,
            triangulos: triangulos_chapas,
            rotulo: rotulo_moveis,
        },
        blocos,
        blocos_fora_do_desenho,
        pecas_fora_do_desenho: pecas_fora_total,
        objetos_fora_do_desenho,
        originais_guardados: originais_guardados_total,
        bytes_originais,
    }
}

/// Os originais guardados: recursos da tabela citados por `recurso_original` de alguma malha, que
/// nenhum `recurso` de malha, textura, relevo ou rugosidade de material cita, e com bytes na
/// sessão. Devolve o recurso e os bytes do arquivo (`tamanho_no_arquivo`), uma vez por recurso.
/// Não conta o original citado por malha sem cena carregada (ver [`originais_mantidos`]).
pub(crate) fn originais_guardados(sessao: &Sessao) -> BTreeMap<Id<Recurso>, u64> {
    let projeto = sessao.projeto();
    let importadas = sessao.cenas_importadas();
    let mut citados_por_outro: BTreeSet<Id<Recurso>> = BTreeSet::new();
    let mut originais: BTreeSet<Id<Recurso>> = BTreeSet::new();
    // O original que uma malha sem cena carregada cita fica: a versão em uso dela não abre.
    let mut mantidos_pela_malha_sem_cena: BTreeSet<Id<Recurso>> = BTreeSet::new();
    for (_, malha) in projeto.malhas().iter() {
        citados_por_outro.insert(malha.recurso);
        originais.extend(malha.recurso_original);
        if !importadas.contains_key(&ChaveCena::do_objeto(malha)) {
            mantidos_pela_malha_sem_cena.extend(malha.recurso_original);
        }
    }
    for (_, mat) in projeto.materiais().iter() {
        citados_por_outro.extend(mat.textura);
        if let Some(mapas) = mat.aparencia.as_ref().and_then(|a| a.mapas.as_ref()) {
            citados_por_outro.extend(mapas.relevo);
            citados_por_outro.extend(mapas.rugosidade);
        }
    }
    let mut guardados = BTreeMap::new();
    for id in originais {
        if citados_por_outro.contains(&id) || mantidos_pela_malha_sem_cena.contains(&id) {
            continue;
        }
        let Some(rec) = projeto.obter(id) else {
            continue;
        };
        let Some(arqs) = sessao.arquivos_dos_recursos().get(&rec.hash) else {
            continue;
        };
        guardados.insert(id, arqs.tamanho_no_arquivo());
    }
    guardados
}

/// Os originais mantidos: recursos citados por `recurso_original` de malha sem cena carregada, com
/// bytes na sessão. A faxina não os tira, porque a versão em uso desse bloco não abre.
pub(crate) fn originais_mantidos(sessao: &Sessao) -> usize {
    let projeto = sessao.projeto();
    let importadas = sessao.cenas_importadas();
    let mut mantidos: BTreeSet<Id<Recurso>> = BTreeSet::new();
    for (_, malha) in projeto.malhas().iter() {
        if importadas.contains_key(&ChaveCena::do_objeto(malha)) {
            continue;
        }
        let Some(original) = malha.recurso_original else {
            continue;
        };
        let Some(rec) = projeto.obter(original) else {
            continue;
        };
        if sessao.arquivos_dos_recursos().contains_key(&rec.hash) {
            mantidos.insert(original);
        }
    }
    mantidos.len()
}

/// Classifica a faixa do orçamento de triângulos sem erro de ponto flutuante:
/// - `Normal`: até 75% (inclusive)
/// - `Atencao`: acima de 75% e até 100% (inclusive)
/// - `Excesso`: acima de 100%
fn classificar_faixa(total: u64, teto: u64) -> FaixaDePeso {
    if teto == 0 {
        return FaixaDePeso::Normal;
    }
    if total > teto {
        FaixaDePeso::Excesso
    } else if u128::from(total) * 100 > u128::from(teto) * 75 {
        FaixaDePeso::Atencao
    } else {
        FaixaDePeso::Normal
    }
}

/// Entrada leve representando um objeto na ordem exata de [`CenaVista::objetos`].
struct EntradaCena {
    e_decoracao: bool,
    triangulos: u64,
    malha: Option<Id<ObjetoMalha>>,
    /// Triângulos de cada peça da decoração, em ordem (vazio nos outros objetos e quando ela não se divide).
    pecas: Vec<u64>,
}

/// Coleta as contagens de triângulos da cena na mesma ordem de [`Sessao::cena_da_obra`].
fn coletar_triangulos_da_cena(
    sessao: &Sessao,
) -> (usize, u64, Vec<EntradaCena>, HashMap<Id<ObjetoMalha>, u64>) {
    let projeto = sessao.projeto();
    let quantidade_chapas = projeto.chapas().len();

    if let Some(cena) = sessao.cena_completa_em_cache() {
        let mut triangulos_chapas = 0u64;
        let mut entradas = Vec::with_capacity(cena.objetos.len());
        let mut por_malha = HashMap::new();
        for obj in cena.objetos.iter() {
            let tris = obj.malha.triangulos.len() as u64;
            let (e_decoracao, malha) = match obj.referencia {
                ReferenciaObjeto::Decoracao { malha } => {
                    por_malha.insert(malha, tris);
                    (true, Some(malha))
                }
                ReferenciaObjeto::Chapa { .. } => {
                    triangulos_chapas = triangulos_chapas.saturating_add(tris);
                    (false, None)
                }
                _ => (false, None),
            };
            // As peças vêm da cena montada: as mesmas faixas que a vista 3D usa.
            let pecas = if e_decoracao {
                obj.pecas
                    .iter()
                    .map(|p| p.triangulos.len() as u64)
                    .collect()
            } else {
                Vec::new()
            };
            entradas.push(EntradaCena {
                e_decoracao,
                triangulos: tris,
                malha,
                pecas,
            });
        }
        return (quantidade_chapas, triangulos_chapas, entradas, por_malha);
    }

    // Sem cena completa em cache: monta apenas chapas + ferragens (sem decorações, custo baixo)
    // e conta os triângulos das decorações (por peça) diretamente a partir das cenas importadas.
    let vazias_importadas = BTreeMap::new();
    let cena_chapas = CenaVista::montar(projeto, &vazias_importadas);
    let mut cena_ferragens = CenaVista::vazia();
    cena_ferragens
        .acrescentar_ferragens(projeto, &crate::edicao_movel::ferragens_para_cena(projeto));
    let desenhos = chapas::forma3d::desenhar_ferragens(projeto, sessao.detalhe_atual_da_vista());
    cena_ferragens.acrescentar_ferragens_desenhadas(
        projeto,
        &crate::edicao_movel::ferragens_desenhadas_para_cena(&desenhos.desenhos),
    );

    let mut triangulos_chapas = 0u64;
    let mut entradas = Vec::with_capacity(
        cena_chapas.objetos.len() + projeto.malhas().len() + cena_ferragens.objetos.len(),
    );
    let mut por_malha = HashMap::new();

    // 1. Chapas (na mesma ordem de `CenaVista::montar`).
    for obj in &cena_chapas.objetos {
        let tris = obj.malha.triangulos.len() as u64;
        if matches!(obj.referencia, ReferenciaObjeto::Chapa { .. }) {
            triangulos_chapas = triangulos_chapas.saturating_add(tris);
        }
        entradas.push(EntradaCena {
            e_decoracao: false,
            triangulos: tris,
            malha: None,
            pecas: Vec::new(),
        });
    }

    // 2. Decorações importadas presentes em `importadas` (na mesma ordem de `projeto.malhas()`).
    let importadas = sessao.cenas_importadas();
    // Bloco inteiro em quarentena não é desenhado (mesmo filtro de `CenaVista`): não pesa.
    for (id_malha, objeto) in projeto.malhas_ativas() {
        let Some(importada) = importadas.get(&ChaveCena::do_objeto(objeto)) else {
            continue;
        };
        let pecas = contar_por_peca(importada, objeto);
        let tris: u64 = pecas.iter().sum();
        por_malha.insert(id_malha, tris);
        entradas.push(EntradaCena {
            e_decoracao: true,
            triangulos: tris,
            malha: Some(id_malha),
            pecas,
        });
    }

    // 3. Ferragens (na mesma ordem de `Sessao::cena_da_obra`).
    for obj in &cena_ferragens.objetos {
        let tris = obj.malha.triangulos.len() as u64;
        entradas.push(EntradaCena {
            e_decoracao: false,
            triangulos: tris,
            malha: None,
            pecas: Vec::new(),
        });
    }

    (quantidade_chapas, triangulos_chapas, entradas, por_malha)
}

/// Quantos triângulos `vista3d::cena` desenha de cada nó de `objeto` (cada um é uma peça da decoração),
/// na ordem dos nós, descontando partes ocultas válidas e partes em quarentena válidas. Só entra o nó
/// com triângulo desenhado: é a mesma divisão de peças da montagem da vista 3D.
///
/// Sem cena montada, esta conta **não desconta os triângulos degenerados** que a montagem descarta (cantos
/// iguais, área quase nula ou coordenada inválida): um bloco com um degenerado conta a mais até a cena ser montada. Por isso o cache do peso
/// guarda se havia cena completa (ver `Sessao::chave_cache_peso`), e o peso muda quando ela é montada.
fn contar_por_peca(importada: &CenaImportada, objeto: &ObjetoMalha) -> Vec<u64> {
    let partes = partes_ocultas_validas(importada, objeto);
    let em_quarentena = partes_em_quarentena_validas(importada, objeto);
    let mut nos_ocultos = HashSet::new();
    let mut corpos_ocultos: HashMap<usize, HashSet<usize>> = HashMap::new();
    for p in partes.validas.into_iter().chain(em_quarentena.isoladas) {
        match p.corpo {
            None => {
                nos_ocultos.insert(p.no);
            }
            Some(c) => {
                corpos_ocultos.entry(p.no).or_default().insert(c);
            }
        }
    }

    contar_pecas_dos_nos(importada, &nos_ocultos, &corpos_ocultos)
}

/// Triângulos desenhados de cada nó de `importada` com malha (na ordem dos nós), descontando os
/// triângulos dos corpos ocultos de `corpos_ocultos` (por nó). Nó sem triângulo desenhado não entra.
/// Sem nada oculto (cena que ainda não é de nenhum bloco), vale o total de cada malha.
fn contar_pecas_dos_nos(
    importada: &CenaImportada,
    nos_ocultos: &HashSet<usize>,
    corpos_ocultos: &HashMap<usize, HashSet<usize>>,
) -> Vec<u64> {
    let mut pecas = Vec::new();
    for (i, no) in importada.nos.iter().enumerate() {
        let Some(malha) = no.malha.and_then(|m| importada.malhas.get(m)) else {
            continue;
        };
        if nos_ocultos.contains(&i) {
            continue;
        }
        let n_malha = malha.triangulos.len();
        let desenhados = if let Some(corpos) = corpos_ocultos.get(&i) {
            let mut ocultos: HashSet<usize> = HashSet::new();
            for &c in corpos {
                if let Some(corpo) = no.corpos.get(c) {
                    for &t in &corpo.triangulos {
                        if t < n_malha {
                            ocultos.insert(t);
                        }
                    }
                }
            }
            n_malha - ocultos.len()
        } else {
            n_malha
        };
        if desenhados > 0 {
            pecas.push(desenhados as u64);
        }
    }
    pecas
}

/// Quem sai do desenho, pela escolha de [`vista3d::limite_de_malha::escolher_fora_do_desenho`] (a mesma da
/// vista 3D), em `Id<ObjetoMalha>`.
struct ForaDoDesenhoDaCena {
    /// Decorações (ou chapas sem id, que não entram aqui) que saíram inteiras, na ordem em que o último
    /// pedaço delas saiu, igual a `ExcessoDeMalha::omitidos`.
    inteiros: Vec<Id<ObjetoMalha>>,
    /// Quantas peças saíram de cada decoração que continua aparecendo em parte.
    pecas: HashMap<Id<ObjetoMalha>, usize>,
}

/// Quem sai do desenho, por índice em `entradas` (inclui a entrada sem id, da importação na previsão).
struct ForaPorIndice {
    /// Os índices que saem inteiros, na ordem em que o último pedaço deles saiu.
    inteiros: Vec<usize>,
    /// Quantas peças saíram de cada índice que continua aparecendo em parte.
    pecas: HashMap<usize, usize>,
}

/// Escolhe o que sai do desenho para a cena caber em `teto_triangulos`, com a mesma regra da vista 3D.
fn calcular_fora_por_indice(entradas: &[EntradaCena], teto_triangulos: u64) -> ForaPorIndice {
    let para_a_escolha: Vec<EntradaDoTeto> = entradas
        .iter()
        .map(|e| EntradaDoTeto {
            e_decoracao: e.e_decoracao,
            triangulos: e.triangulos,
            pecas: e.pecas.clone(),
        })
        .collect();
    let saida = escolher_fora_do_desenho(&para_a_escolha, teto_triangulos);
    let n = entradas.len();
    let mut inteiro = vec![false; n];
    let mut pecas_saidas = vec![0usize; n];
    let mut ultima = vec![0usize; n];
    for (pos, s) in saida.iter().enumerate() {
        match s.peca {
            None => inteiro[s.objeto] = true,
            Some(_) => pecas_saidas[s.objeto] += 1,
        }
        ultima[s.objeto] = pos;
    }
    // Sai inteiro: o próprio objeto, ou todas as peças dele.
    let sai_inteiro = |i: usize| {
        inteiro[i] || (pecas_saidas[i] > 0 && pecas_saidas[i] == entradas[i].pecas.len())
    };
    let mut inteiros = Vec::new();
    for (pos, s) in saida.iter().enumerate() {
        let i = s.objeto;
        if sai_inteiro(i) && ultima[i] == pos {
            inteiros.push(i);
        }
    }
    let mut pecas = HashMap::new();
    for (i, &saidas) in pecas_saidas.iter().enumerate() {
        if saidas > 0 && !sai_inteiro(i) {
            pecas.insert(i, saidas);
        }
    }
    ForaPorIndice { inteiros, pecas }
}

/// Escolhe o que sai do desenho para a cena caber em `teto_triangulos`, com a mesma regra da vista 3D.
/// Só as decorações têm id: chapa e a entrada sem id ficam de fora desta lista.
fn calcular_fora_do_desenho(entradas: &[EntradaCena], teto_triangulos: u64) -> ForaDoDesenhoDaCena {
    let por_indice = calcular_fora_por_indice(entradas, teto_triangulos);
    let inteiros = por_indice
        .inteiros
        .iter()
        .filter_map(|&i| entradas[i].malha)
        .collect();
    let pecas = por_indice
        .pecas
        .iter()
        .filter_map(|(&i, &saidas)| entradas[i].malha.map(|id| (id, saidas)))
        .collect();
    ForaDoDesenhoDaCena { inteiros, pecas }
}

/// Soma o tamanho de todos os recursos citados na tabela `projeto.recursos()`, sem duplicar
/// entradas com o mesmo nome (`<hash>.<ext>`).
fn calcular_bytes_recursos_citados(sessao: &Sessao) -> u64 {
    let projeto = sessao.projeto();
    let mut vistos = BTreeSet::new();
    let mut total = 0u64;
    for (id_rec, rec) in projeto.recursos().iter() {
        let chave = format!("{}.{}", rec.hash, rec.extensao);
        if !vistos.insert(chave) {
            continue;
        }
        total = total.saturating_add(tamanho_do_recurso_na_sessao(sessao, id_rec));
    }
    total
}

/// Tamanho estimado em bytes de um recurso específico no arquivo `.axarq`.
fn tamanho_do_recurso_na_sessao(sessao: &Sessao, id_recurso: Id<Recurso>) -> u64 {
    let Some(rec) = sessao.projeto().obter(id_recurso) else {
        return 0;
    };
    if let Some(arqs) = sessao.arquivos_dos_recursos().get(&rec.hash) {
        return arqs.tamanho_no_arquivo();
    }
    if let Some(img) = sessao.imagens_do_catalogo().get(&id_recurso) {
        return img.len() as u64;
    }
    sessao.retido_no_arquivo_por_hash(&rec.hash).unwrap_or(0)
}

/// Tamanho em bytes do JSON do projeto (sem compressão) somado aos laudos citados presentes na sessão.
fn calcular_bytes_json_e_laudos(sessao: &Sessao) -> u64 {
    let projeto = sessao.projeto();
    let json_projeto = serde_json::to_vec(projeto).map_or(0, |v| v.len() as u64);

    let mut laudos_citados = BTreeSet::new();
    for (_, malha) in projeto.malhas().iter() {
        if let Some(chave) = &malha.laudo {
            laudos_citados.insert(chave.nome_arquivo());
        }
    }
    let mut json_laudos = 0u64;
    for nome in laudos_citados {
        if let Some(bytes) = sessao.laudos().get(&nome) {
            json_laudos = json_laudos.saturating_add(bytes.len() as u64);
        }
    }
    json_projeto.saturating_add(json_laudos)
}

/// Soma os bytes das texturas codificadas de `cena` (deduplicando `Arc<[u8]>` compartilhados) e
/// indica se alguma textura pode ser reduzida para `regras.lado_reduzido_px` (2048 px) ou está
/// acima de `regras.bytes_max_textura`.
fn inspecionar_texturas_da_cena(cena: &CenaImportada, regras: &RegrasDeInspecao) -> (u64, bool) {
    let mut vistos: HashSet<usize> = HashSet::new();
    let mut total_bytes = 0u64;
    let mut reduzivel = false;

    for tex in &cena.texturas {
        let Some(bytes) = tex.bytes.as_ref() else {
            continue;
        };
        let ptr = Arc::as_ptr(bytes) as *const u8 as usize;
        if !vistos.insert(ptr) {
            continue;
        }
        let tam = bytes.len() as u64;
        total_bytes = total_bytes.saturating_add(tam);
        if tam > regras.bytes_max_textura {
            reduzivel = true;
        } else if let Some((w, h)) = dimensoes_rapidas_imagem(bytes)
            && w.max(h) > regras.lado_reduzido_px
        {
            reduzivel = true;
        }
    }
    (total_bytes, reduzivel)
}

/// Lê `(largura, altura)` diretamente do cabeçalho PNG ou JPEG sem decodificar os pixels.
fn dimensoes_rapidas_imagem(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: assinatura de 8 bytes + chunk IHDR (largura nos bytes 16..20, altura em 20..24).
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    // JPEG: varre marcadores até encontrar um SOF (Start of Frame).
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 4 <= bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marcador = bytes[i];
            i += 1;
            // Marcadores sem comprimento (SOI, EOI, RST0..RST7, TEM).
            if marcador == 0xD8
                || marcador == 0xD9
                || marcador == 0x01
                || (0xD0..=0xD7).contains(&marcador)
            {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if len < 2 || i + len > bytes.len() {
                break;
            }
            // SOF0..SOF3, SOF5..SOF7, SOF9..SOF11, SOF13..SOF15
            let e_sof = matches!(
                marcador,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            );
            if e_sof && len >= 7 {
                let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                return Some((w, h));
            }
            i += len;
        }
    }
    None
}

/// Formata bytes em MB com vírgula decimal em português (1 casa abaixo de 100 MB, inteiro acima).
pub fn formatar_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 100.0 {
        format!("{:.0}", mb)
    } else {
        format!("{:.1}", mb).replace('.', ",")
    }
}

/// Formata quantidade de triângulos em milhões com uma casa decimal e vírgula (`"2,4"`).
pub fn formatar_milhoes(triangulos: u64) -> String {
    let decimos = (triangulos + 50_000) / 100_000;
    let inteiro = decimos / 10;
    let casa = decimos % 10;
    if casa == 0 {
        inteiro.to_string()
    } else {
        format!("{inteiro},{casa}")
    }
}

/// Aplica a correção B11 (redução de texturas) sobre `cena`, retornando a cena corrigida e a
/// quantidade de texturas reduzidas.
fn aplicar_correcao_b11(cena: &CenaImportada) -> (CenaImportada, u64) {
    let mut regras = RegrasDeInspecao::padrao();
    // Primeiro tenta com os limites padrão do B11 (lado > 4096 px ou > 8 MiB).
    let laudo_b11 = Laudo {
        versao_das_regras: regras.versao,
        mm_por_unidade: cena.mm_por_unidade,
        achados: vec![Achado {
            codigo: Codigo::B11,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: None,
        }],
        resumo: ResumoDoLaudo::default(),
    };
    let (corrigida, feitas) = inspecao::corrigir(cena, &laudo_b11, &regras);
    let reduzidas = feitas
        .iter()
        .filter(|f| f.codigo == Codigo::B11)
        .map(|f| f.quantidade)
        .sum::<u64>();
    if reduzidas > 0 {
        return (corrigida, reduzidas);
    }

    // Se nenhuma textura passou de 4096 px, mas há texturas maiores que 2048 px, aplica o mesmo
    // motor B11 com limiar igual ao tamanho reduzido (2048 px).
    regras.lado_max_px = regras.lado_reduzido_px;
    let (corrigida2, feitas2) = inspecao::corrigir(cena, &laudo_b11, &regras);
    let reduzidas2 = feitas2
        .iter()
        .filter(|f| f.codigo == Codigo::B11)
        .map(|f| f.quantidade)
        .sum::<u64>();
    (corrigida2, reduzidas2)
}

impl Sessao {
    /// Calcula (com cache por geração do histórico) o peso atual do projeto.
    pub fn peso_do_projeto(&self) -> PesoDoProjeto {
        peso_do_projeto(self)
    }

    /// Seleciona no projeto os blocos informados (substituindo a seleção atual). Devolve quantos
    /// blocos válidos foram selecionados.
    pub fn selecionar_blocos(&mut self, objetos: &[Id<ObjetoMalha>]) -> usize {
        let validos: Vec<Id<ObjetoMalha>> = objetos
            .iter()
            .copied()
            .filter(|&id| self.projeto().malhas().contem(id))
            .collect();
        if validos.is_empty() {
            return 0;
        }
        let itens: Vec<Item> = validos.iter().copied().map(Item::Decoracao).collect();
        self.substituir_selecao_por_itens(itens);
        let qtd = validos.len();
        if qtd == 1 {
            if let Some(obj) = self.projeto().obter(validos[0]) {
                self.definir_mensagem(format!("Selecionado: {}", obj.nome));
            }
        } else {
            self.definir_mensagem(format!("Selecionados: {qtd} blocos"));
        }
        qtd
    }

    /// Exclui um bloco importado do projeto, numa transação desfazível que também limpa recursos
    /// órfãos (voltando tudo intacto ao desfazer).
    pub fn excluir_bloco(&mut self, objeto: Id<ObjetoMalha>) -> Result<(), ErroQuarentena> {
        self.excluir_blocos(&[objeto]).map(|_| ())
    }

    /// Exclui um conjunto de blocos importados (por exemplo, todas as cópias de um grupo no painel
    /// "Peso do projeto") numa única transação desfazível.
    pub fn excluir_blocos(&mut self, objetos: &[Id<ObjetoMalha>]) -> Result<usize, ErroQuarentena> {
        if self.somente_leitura() {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        let mut ids: Vec<Id<ObjetoMalha>> = objetos
            .iter()
            .copied()
            .filter(|&id| self.projeto().malhas().contem(id))
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return Err(ErroQuarentena::Inexistente);
        }

        let primeiro_nome = self
            .projeto()
            .obter(ids[0])
            .map(|m| m.nome.clone())
            .unwrap_or_else(|| "bloco".to_owned());
        let titulo = if ids.len() == 1 {
            format!("Excluir {primeiro_nome}")
        } else {
            format!("Excluir {} cópias de {primeiro_nome}", ids.len())
        };

        let mut recursos_candidatos: BTreeSet<Id<Recurso>> = BTreeSet::new();
        for &id in &ids {
            if let Some(m) = self.projeto().obter(id) {
                recursos_candidatos.insert(m.recurso);
                if let Some(orig) = m.recurso_original {
                    recursos_candidatos.insert(orig);
                }
            }
        }

        let ids_tx = ids.clone();
        let candidatos_tx: Vec<Id<Recurso>> = recursos_candidatos.into_iter().collect();
        let ((), registro) = self
            .executar_transacao_peso(&titulo, move |tx| {
                for &id in &ids_tx {
                    tx.remover(id)?;
                }
                for id_rec in candidatos_tx {
                    let projeto = tx.projeto();
                    let citado_por_imagem = projeto.materiais().iter().any(|(_, m)| {
                        m.textura == Some(id_rec)
                            || m.aparencia
                                .as_ref()
                                .and_then(|a| a.mapas.as_ref())
                                .is_some_and(|mapas| {
                                    mapas.relevo == Some(id_rec) || mapas.rugosidade == Some(id_rec)
                                })
                    });
                    let citado_por_malha = projeto
                        .malhas()
                        .iter()
                        .any(|(_, m)| m.recurso == id_rec || m.recurso_original == Some(id_rec));
                    if !citado_por_imagem
                        && !citado_por_malha
                        && !crate::sessao::arquiteto::indice_citado(&projeto, id_rec)
                        && projeto.recursos().contem(id_rec)
                    {
                        tx.remover(id_rec)?;
                    }
                }
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;

        self.finalizar_transacao_peso(registro, &ids);
        self.definir_mensagem(if ids.len() == 1 {
            format!("Excluído: {primeiro_nome}")
        } else {
            format!("Excluídas {} cópias de {primeiro_nome}", ids.len())
        });
        Ok(ids.len())
    }

    /// Aplica a correção B11 do Q2 nas texturas de um bloco importado, regrava a versão limpa em
    /// GLB pelo Q3 e troca o recurso do bloco (registrando o arquivo recebido em `arquivo_original`),
    /// tudo numa operação desfazível. É a sequência de
    /// [`Sessao::pedido_de_reducao_de_texturas_do_bloco`], [`PedidoDeReducaoTexturas::calcular`] e
    /// [`Sessao::aplicar_reducao_de_texturas`].
    pub fn reduzir_texturas_do_bloco(
        &mut self,
        objeto: Id<ObjetoMalha>,
    ) -> Result<ResultadoReducaoTexturas, ErroQuarentena> {
        let pedido = self.pedido_de_reducao_de_texturas_do_bloco(objeto)?;
        let versao = pedido.calcular()?;
        self.aplicar_reducao_de_texturas(pedido, versao)
    }

    /// Aplica a correção B11 em todas as cópias que compartilham `recurso`, numa única transação
    /// desfazível, registrando o arquivo recebido em `arquivo_original`.
    pub fn reduzir_texturas_do_recurso(
        &mut self,
        recurso: Id<Recurso>,
    ) -> Result<ResultadoReducaoTexturas, ErroQuarentena> {
        let pedido = self.pedido_de_reducao_de_texturas_do_recurso(recurso)?;
        let versao = pedido.calcular()?;
        self.aplicar_reducao_de_texturas(pedido, versao)
    }

    /// O pedido de reduzir as texturas de um bloco: copia o bloco e a cena dele para o cálculo.
    pub fn pedido_de_reducao_de_texturas_do_bloco(
        &self,
        objeto: Id<ObjetoMalha>,
    ) -> Result<PedidoDeReducaoTexturas, ErroQuarentena> {
        let recurso = self
            .projeto()
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?
            .recurso;
        self.pedido_de_reducao_de_texturas(recurso, &[objeto], false)
    }

    /// O pedido de reduzir as texturas de todas as cópias de `recurso`.
    pub fn pedido_de_reducao_de_texturas_do_recurso(
        &self,
        recurso: Id<Recurso>,
    ) -> Result<PedidoDeReducaoTexturas, ErroQuarentena> {
        let objetos: Vec<Id<ObjetoMalha>> = self
            .projeto()
            .malhas()
            .iter()
            .filter(|(_, m)| m.recurso == recurso)
            .map(|(id, _)| id)
            .collect();
        self.pedido_de_reducao_de_texturas(recurso, &objetos, true)
    }

    fn pedido_de_reducao_de_texturas(
        &self,
        recurso_antigo: Id<Recurso>,
        objetos: &[Id<ObjetoMalha>],
        todas_as_copias: bool,
    ) -> Result<PedidoDeReducaoTexturas, ErroQuarentena> {
        if self.somente_leitura() {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        if objetos.is_empty() {
            return Err(ErroQuarentena::Inexistente);
        }
        let mut blocos = Vec::with_capacity(objetos.len());
        for &id in objetos {
            let copia = self
                .projeto()
                .obter(id)
                .ok_or(ErroQuarentena::Inexistente)?
                .clone();
            blocos.push((id, copia));
        }
        let primeiro = blocos
            .first()
            .map(|(_, copia)| copia)
            .ok_or(ErroQuarentena::Inexistente)?;
        let cena_original = self
            .cenas_importadas()
            .get(&ChaveCena::do_objeto(primeiro))
            .ok_or_else(|| {
                ErroQuarentena::Invalido(
                    "o modelo deste bloco não está carregado na sessão".to_owned(),
                )
            })?
            .as_ref()
            .clone();
        Ok(PedidoDeReducaoTexturas {
            recurso_antigo,
            blocos,
            cena_original,
            todas_as_copias,
        })
    }

    /// Grava no projeto as texturas reduzidas já calculadas ([`PedidoDeReducaoTexturas::calcular`]),
    /// numa única transação desfazível. Recusa, sem gravar nada, se algum bloco do pedido mudou
    /// desde que o pedido começou.
    pub fn aplicar_reducao_de_texturas(
        &mut self,
        pedido: PedidoDeReducaoTexturas,
        versao: VersaoReduzida,
    ) -> Result<ResultadoReducaoTexturas, ErroQuarentena> {
        if self.somente_leitura() {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        if pedido
            .blocos
            .iter()
            .any(|(id, copia)| self.projeto().obter(*id) != Some(copia))
        {
            return Err(ErroQuarentena::Invalido(
                "um dos blocos mudou enquanto as texturas eram reduzidas; nada foi alterado. Tente de novo.".to_owned(),
            ));
        }
        // No pedido de todas as cópias, uma cópia criada (ou apagada) durante o cálculo não recebe o
        // resultado: recusa, como para um bloco que mudou.
        if pedido.todas_as_copias
            && copias_do_recurso(self.projeto(), pedido.recurso_antigo)
                != pedido.blocos.iter().map(|(id, _)| *id).collect()
        {
            return Err(ErroQuarentena::Invalido(
                "as cópias do bloco mudaram enquanto as texturas eram reduzidas; nada foi alterado. Tente de novo.".to_owned(),
            ));
        }
        let PedidoDeReducaoTexturas {
            recurso_antigo,
            blocos,
            ..
        } = pedido;
        let VersaoReduzida {
            glb_bytes,
            cena_limpa,
            hash,
            nova_chave,
            novo_laudo,
            texturas_reduzidas,
            bytes_textura_antes,
            bytes_textura_depois,
        } = versao;
        let primeiro = blocos
            .first()
            .map(|(_, copia)| copia.nome.clone())
            .ok_or(ErroQuarentena::Inexistente)?;
        let nome_base = self
            .projeto()
            .obter(recurso_antigo)
            .and_then(|r| {
                std::path::Path::new(&r.nome_original)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_owned)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| primeiro.clone());
        let nome_glb = format!("{nome_base}.glb");

        // Guarda os bytes do novo recurso GLB e do novo laudo na sessão antes da transação.
        self.registrar_arquivo_de_recurso(
            hash.clone(),
            ArquivosDoRecurso {
                nome_arquivo: nome_glb.clone(),
                extensao_do_formato: "glb".to_owned(),
                principal: glb_bytes.into(),
                externos: BTreeMap::new(),
            },
        );
        let _ = self.registrar_laudo(&nova_chave, &novo_laudo);

        // Se já existir recurso igual na tabela, reutiliza; senão cria dentro da transação.
        let recurso_existente = self
            .projeto()
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == hash && r.extensao == "glb")
            .map(|(id, _)| id);

        let objetos_vec: Vec<Id<ObjetoMalha>> = blocos.iter().map(|(id, _)| *id).collect();
        let titulo = if objetos_vec.len() == 1 {
            format!("Reduzir texturas de {primeiro}")
        } else {
            format!(
                "Reduzir texturas de {primeiro} ({} cópias)",
                objetos_vec.len()
            )
        };
        let nome_original_tx = nome_glb;
        let hash_tx = hash;

        let (novo_recurso, copias_atualizadas) =
            self.passo_unico(|sessao| -> Result<(Id<Recurso>, usize), ErroQuarentena> {
                let id_novo = match recurso_existente {
                    Some(id) => id,
                    None => {
                        let (id_rec, registro) = sessao
                            .executar_transacao_peso(&titulo, move |tx| {
                                Ok(tx.inserir(Recurso {
                                    nome_original: nome_original_tx.clone(),
                                    extensao: "glb".to_owned(),
                                    hash: hash_tx.clone(),
                                }))
                            })
                            .map_err(ErroQuarentena::Projeto)?;
                        sessao.finalizar_transacao_peso_sem_deselecionar(registro);
                        id_rec
                    }
                };

                // Registra a cena limpa na sessão antes de trocar o recurso das cópias.
                sessao.registrar_cena_importada(ChaveCena::nova(id_novo, None), cena_limpa);

                let mut atualizadas = 0usize;
                for &id_obj in &objetos_vec {
                    sessao.trocar_recurso_registrando_arquivo(
                        id_obj,
                        id_novo,
                        Some(nova_chave.clone()),
                        modelo::TRECHO_TEXTURAS_REDUZIDAS,
                    )?;
                    atualizadas += 1;
                }
                Ok((id_novo, atualizadas))
            })?;

        self.definir_mensagem(format!(
            "Texturas reduzidas em {primeiro}: {} {}",
            texturas_reduzidas,
            if texturas_reduzidas == 1 {
                "imagem"
            } else {
                "imagens"
            }
        ));

        Ok(ResultadoReducaoTexturas {
            novo_recurso,
            texturas_reduzidas,
            copias_atualizadas,
            bytes_textura_antes,
            bytes_textura_depois,
        })
    }
}

/// O pedido de reduzir texturas: a cena original, o recurso e os blocos como estavam quando o
/// pedido começou. Não guarda referência à sessão, então o cálculo pode rodar em segundo plano.
#[derive(Debug)]
pub struct PedidoDeReducaoTexturas {
    recurso_antigo: Id<Recurso>,
    blocos: Vec<(Id<ObjetoMalha>, ObjetoMalha)>,
    cena_original: CenaImportada,
    /// Pedido de todas as cópias do recurso (e não de um bloco): a aplicação confere as cópias.
    todas_as_copias: bool,
}

/// Os objetos do projeto que usam `recurso`.
pub(crate) fn copias_do_recurso(
    projeto: &Projeto,
    recurso: Id<Recurso>,
) -> BTreeSet<Id<ObjetoMalha>> {
    projeto
        .malhas()
        .iter()
        .filter(|(_, m)| m.recurso == recurso)
        .map(|(id, _)| id)
        .collect()
}

/// As texturas já reduzidas: a versão limpa em GLB, a cena relida, o hash, o laudo e os números.
#[derive(Debug)]
pub struct VersaoReduzida {
    glb_bytes: Vec<u8>,
    cena_limpa: CenaImportada,
    hash: String,
    nova_chave: ChaveDoLaudo,
    novo_laudo: Laudo,
    texturas_reduzidas: u64,
    bytes_textura_antes: u64,
    bytes_textura_depois: u64,
}

impl PedidoDeReducaoTexturas {
    /// Calcula a redução B11 e a versão limpa em GLB (Q3), relê e mede. Não toca na sessão.
    pub fn calcular(&self) -> Result<VersaoReduzida, ErroQuarentena> {
        let regras = RegrasDeInspecao::padrao();
        let (bytes_textura_antes, _) = inspecionar_texturas_da_cena(&self.cena_original, &regras);
        let (cena_corrigida, texturas_reduzidas) = aplicar_correcao_b11(&self.cena_original);
        if texturas_reduzidas == 0 {
            return Err(ErroQuarentena::Invalido(
                "Este bloco não tem texturas acima do limite para reduzir.".to_owned(),
            ));
        }

        // Regrava a versão limpa em GLB compacto e determinístico (Q3).
        let glb_bytes = importador::escrita_glb::escrever_glb(&cena_corrigida)
            .map_err(|e| ErroQuarentena::Invalido(e.to_string()))?;
        let cena_limpa = crate::leitura_de_modelo::ler(
            Formato::Glb,
            &glb_bytes,
            &SemRecursos,
            &Opcoes::default(),
            &importador::Acompanhamento::default(),
        )
        .map_err(|e| ErroQuarentena::Invalido(format!("erro ao reler GLB limpo: {e}")))?;
        let (bytes_textura_depois, _) = inspecionar_texturas_da_cena(&cena_limpa, &regras);

        let hash = hash_sha256(&glb_bytes);
        // Reexamina a cena limpa para gravar o laudo atualizado.
        let novo_laudo = inspecao::inspecionar(&cena_limpa, &regras);
        let nova_chave = ChaveDoLaudo {
            hash_recurso: hash.clone(),
            mm_por_unidade: cena_limpa.mm_por_unidade,
            versao_regras: regras.versao,
        };
        Ok(VersaoReduzida {
            glb_bytes,
            cena_limpa,
            hash,
            nova_chave,
            novo_laudo,
            texturas_reduzidas,
            bytes_textura_antes,
            bytes_textura_depois,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::texto_do_aviso;

    #[test]
    fn texto_da_barra_cobre_so_blocos_so_pecas_e_os_dois() {
        assert_eq!(texto_do_aviso(0, 0), None);
        assert_eq!(
            texto_do_aviso(1, 0).as_deref(),
            Some("1 bloco não aparece: projeto pesado demais")
        );
        assert_eq!(
            texto_do_aviso(2, 0).as_deref(),
            Some("2 blocos não aparecem: projeto pesado demais")
        );
        assert_eq!(
            texto_do_aviso(0, 1).as_deref(),
            Some("1 peça de bloco importado não aparece: projeto pesado demais")
        );
        assert_eq!(
            texto_do_aviso(0, 12).as_deref(),
            Some("12 peças de blocos importados não aparecem: projeto pesado demais")
        );
        assert_eq!(
            texto_do_aviso(1, 12).as_deref(),
            Some("1 bloco e 12 peças de blocos importados não aparecem: projeto pesado demais")
        );
        assert_eq!(
            texto_do_aviso(2, 1).as_deref(),
            Some("2 blocos e 1 peça de bloco importado não aparecem: projeto pesado demais")
        );
    }
}
