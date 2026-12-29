//! Malhas por elemento, pela `ifc-lite-geometry`. Todo uso dos tipos da biblioteca fica aqui:
//! a API pública entrega [`MalhaLida`], com as posições em f32 relativas ao centro da caixa do
//! objeto (a origem, em f64, fica em `origem_mm`) e a caixa em f64. A RTC do modelo é pedida à
//! biblioteca, que subtrai em f64 antes de estreitar: sem ela, um modelo longe da origem (6,59 km)
//! perde até 0,5 mm no f32 da própria biblioteca (ver `docs/leitor-ifc-etapa0.md`, §4).
//!
//! Os elementos são processados um a um, **sequencialmente, na thread de leitura**, e cada um
//! roda dentro de uma [`ExecutionAccount`] própria: o teto de memória do objeto (triângulos por
//! objeto convertidos em bytes, ver [`BYTES_POR_TRIANGULO_CONTA`]) é conferido pela biblioteca no
//! meio da montagem, e o cancelamento da leitura chega até ela por `cancel()`. A biblioteca usa o
//! pool do rayon só para as faces de `IfcFacetedBrep` (um `par_iter`, com o estado de recursos
//! escondido); esse pool propaga o panic para quem chamou, e a proteção da leitura
//! (`catch_unwind` na thread) o pega. Ver `docs/leitor-ifc-etapa0.md`.

use std::collections::{HashMap, HashSet};

use ifc_lite_core::{
    DecodedEntity, EntityDecoder, RtcVerdict, is_subtype_of_for_schema, resolve_length_unit,
};
use ifc_lite_geometry::resource::{
    Dimension, ExecutionAccount, ExecutionPolicy, ProgramStop, ResourceFailure, ResourceLimits,
};
use ifc_lite_geometry::{GeometryRouter, Mesh};

use crate::Controle;
use crate::erro::{Erro, Limite};
use crate::escaneio::{Escaneio, Registro, para_cada_referencia};
use crate::formato::{conteudo_entre_parenteses, dividir_argumentos, texto_de_argumento};
use crate::opcoes::{BYTES_POR_TRIANGULO_CONTA, ITENS_MAXIMOS_DO_VAO, Opcoes};
use crate::relatorio::{Caixa, FALHAS_DETALHADAS_MAXIMAS, FalhaDeElemento, Relatorio};

/// Malha de um elemento de construção, pronta para o programa.
#[derive(Debug, Clone, PartialEq)]
pub struct MalhaLida {
    /// Número do registro no arquivo (`#n`).
    pub id_express: u32,
    /// GlobalId do elemento (22 caracteres).
    pub global_id: String,
    /// Tipo IFC do elemento (ex.: `IFCWALL`).
    pub tipo_ifc: String,
    /// Posições dos vértices (x, y, z em sequência), em mm, **relativas** a [`origem_mm`](Self::origem_mm).
    pub posicoes: Vec<f32>,
    /// Origem das posições, em mm, no sistema do projeto (f64): o ponto do mundo de um vértice é
    /// `origem_mm + posicoes[i]`, ou [`MalhaLida::ponto_mm`].
    pub origem_mm: [f64; 3],
    /// Normais dos vértices (mesmo tamanho de `posicoes`).
    pub normais: Vec<f32>,
    /// Triângulos (três índices por triângulo) sobre os vértices.
    pub indices: Vec<u32>,
    /// Caixa alinhada aos eixos do elemento, em mm (calculada em f64, antes de estreitar).
    pub caixa_mm: Caixa,
}

impl MalhaLida {
    /// Triângulos da malha.
    pub fn triangulos(&self) -> usize {
        self.indices.len() / 3
    }

    /// Ponto do mundo do vértice `i`, em mm (f64): `origem_mm` mais a posição relativa.
    pub fn ponto_mm(&self, i: usize) -> [f64; 3] {
        let p = &self.posicoes[3 * i..3 * i + 3];
        [0, 1, 2].map(|k| self.origem_mm[k] + f64::from(p[k]))
    }

    /// Bytes guardados na malha: posições, normais e índices.
    pub(crate) fn bytes(&self) -> u64 {
        let floats = self.posicoes.len() + self.normais.len() + self.indices.len();
        floats as u64 * 4
    }
}

/// Fator de metros para milímetros (a biblioteca entrega em metros).
const MM_POR_METRO: f64 = 1000.0;

/// RTC do modelo, em metros: o centro dos elementos quando o modelo está longe da origem, como a
/// biblioteca decide pela amostra de elementos (zero se estiver perto, ou se a escala não for
/// utilizável). A biblioteca subtrai essa RTC das posições dela em f64 antes de estreitar.
fn rtc_do_modelo(texto: &[u8], escala: f64, decodificador: &mut EntityDecoder) -> [f64; 3] {
    if !(escala.is_finite() && escala > 0.0) {
        return [0.0; 3];
    }
    match GeometryRouter::with_scale(escala).detect_rtc_offset_for_file(texto, decodificador) {
        Some(RtcVerdict::Large { anchor }) => [anchor.0, anchor.1, anchor.2],
        _ => [0.0; 3],
    }
}

/// Escala de metros por unidade do projeto, como a biblioteca de geometria a calcula: a unidade
/// declarada em `IFCPROJECT`, ou NaN quando o fator declarado não é utilizável (a geometria recusa
/// em vez de adivinhar). Sem projeto legível, vale 1.
///
/// É esta função, e não `GeometryRouter::with_units`, que monta o roteador: `with_units` arma o
/// cache de deduplicação de conteúdo, que a biblioteca não contabiliza. Com uma conta limitada,
/// esse cache recusa quase todo elemento (`UnsupportedCoverage`: 114 de 216 no Duplex da revisão).
fn escala_de_geometria(decodificador: &mut EntityDecoder) -> f64 {
    let Some(projeto) = decodificador.project_id() else {
        return 1.0;
    };
    match resolve_length_unit(decodificador, projeto) {
        Ok(unidade) => unidade.for_geometry().unwrap_or(f64::NAN),
        Err(_) => 1.0,
    }
}

/// Nome da unidade de comprimento do projeto, como está no arquivo (ex.: `MILLIMETRE`, `inch`). A
/// escala é a da biblioteca (`Relatorio::escala_metros`), que segue o mesmo caminho: o
/// `IFCPROJECT` aponta para o `IFCUNITASSIGNMENT` do projeto (argumento `UnitsInContext`, o nono
/// nas duas versões do esquema), e a unidade é a primeira de comprimento dessa atribuição. Sem essa
/// cadeia, vale `METRE`. (Um arquivo com outra atribuição, de outro contexto, não muda a unidade.)
pub(crate) fn unidade_de_comprimento(texto: &[u8], escaneio: &Escaneio) -> String {
    atribuicao_do_projeto(texto, escaneio)
        .and_then(|atribuicao| {
            let mut unidades = Vec::new();
            para_cada_referencia(&texto[atribuicao.inicio..atribuicao.fim], |id| {
                unidades.push(id)
            });
            unidades.into_iter().find_map(|id| {
                let unidade = escaneio.registros.iter().find(|r| r.id == id)?;
                nome_de_comprimento(texto, unidade)
            })
        })
        .unwrap_or_else(|| "METRE".to_string())
}

/// O `IFCUNITASSIGNMENT` referenciado pelo `IFCPROJECT` (`None` se o projeto ou a atribuição não
/// existem, ou se a referência não aponta para um `IFCUNITASSIGNMENT`).
fn atribuicao_do_projeto<'a>(texto: &[u8], escaneio: &'a Escaneio) -> Option<&'a Registro> {
    let projeto = escaneio.registros.iter().find(|r| r.tipo == "IFCPROJECT")?;
    let args = conteudo_entre_parenteses(&texto[projeto.inicio..projeto.fim])?;
    let unidades_no_projeto = dividir_argumentos(args).get(8).copied()?;
    let mut id = None;
    para_cada_referencia(unidades_no_projeto.as_bytes(), |r| {
        id.get_or_insert(r);
    });
    escaneio
        .registros
        .iter()
        .find(|r| Some(r.id) == id && r.tipo == "IFCUNITASSIGNMENT")
}

/// Nome de uma unidade de comprimento: `IFCSIUNIT(*, .LENGTHUNIT., prefixo, nome)` vira o prefixo
/// mais o nome (`MILLIMETRE`); `IFCCONVERSIONBASEDUNIT(dimensões, .LENGTHUNIT., nome, fator)`
/// vira o próprio nome. `None` se não for unidade de comprimento.
fn nome_de_comprimento(texto: &[u8], registro: &Registro) -> Option<String> {
    if registro.tipo != "IFCSIUNIT" && registro.tipo != "IFCCONVERSIONBASEDUNIT" {
        return None;
    }
    let args = conteudo_entre_parenteses(&texto[registro.inicio..registro.fim])?;
    let partes = dividir_argumentos(args);
    if partes.get(1).copied() != Some(".LENGTHUNIT.") {
        return None;
    }
    if registro.tipo == "IFCSIUNIT" {
        // `$` no prefixo quer dizer sem prefixo.
        if partes.len() < 4 {
            return None;
        }
        let prefixo = if partes[2] == "$" {
            ""
        } else {
            partes[2].trim_matches('.')
        };
        Some(format!("{prefixo}{}", partes[3].trim_matches('.')))
    } else {
        texto_de_argumento(partes.get(2)?)
    }
}

/// Nome da aplicação (`ApplicationFullName`) do primeiro `IFCAPPLICATION`, se houver.
pub(crate) fn aplicativo(texto: &[u8], escaneio: &Escaneio) -> Option<String> {
    let registro = escaneio
        .registros
        .iter()
        .find(|r| r.tipo == "IFCAPPLICATION")?;
    let args = conteudo_entre_parenteses(&texto[registro.inicio..registro.fim])?;
    let partes = dividir_argumentos(args);
    texto_de_argumento(partes.get(2)?)
}

/// GlobalId de um registro (primeiro argumento), lido do texto. Vazio se não der para ler.
fn global_id_do_registro(texto: &[u8], registro: &Registro) -> String {
    conteudo_entre_parenteses(&texto[registro.inicio..registro.fim])
        .and_then(|args| dividir_argumentos(args).first().copied())
        .and_then(texto_de_argumento)
        .unwrap_or_default()
}

/// Registra a falha de um elemento: uma vez no resumo por tipo e categoria, e com o detalhe (tipo,
/// GlobalId e motivo) até [`FALHAS_DETALHADAS_MAXIMAS`]. O arquivo segue sem o elemento.
fn registrar_falha(
    relatorio: &mut Relatorio,
    texto: &[u8],
    registro: &Registro,
    categoria: &str,
    motivo: String,
) {
    relatorio.elementos_com_falha += 1;
    let resumo: String = categoria.chars().take(100).collect();
    *relatorio
        .falhas
        .entry(format!("{}: {resumo}", registro.tipo))
        .or_default() += 1;
    if relatorio.falhas_de_elementos.len() < FALHAS_DETALHADAS_MAXIMAS {
        relatorio.falhas_de_elementos.push(FalhaDeElemento {
            id_express: registro.id,
            tipo: registro.tipo.clone(),
            global_id: global_id_do_registro(texto, registro),
            motivo,
        });
    } else {
        relatorio.falhas_de_elementos_omitidas += 1;
    }
}

/// Os elementos de construção de um modelo escaneado: o que a geração de malhas percorre.
pub(crate) struct Elementos<'a> {
    /// Registros do arquivo, na ordem do arquivo.
    pub registros: &'a [Registro],
    /// Índices (em `registros`) dos elementos de construção.
    pub produtos: &'a [usize],
    /// Nome do esquema da biblioteca (`IFC2X3`, `IFC4`, `IFC4X3`).
    pub esquema: &'a str,
}

/// Gera as malhas de todos os elementos de construção. Cada elemento tem a sua conta, com o teto de
/// memória de saída (`output_bytes`) e o orçamento de trabalho (`live_bytes` e `copy_bytes`). Um
/// elemento que passa de algum teto, ou que a biblioteca não sabe montar, vira falha dele no
/// relatório e o arquivo segue. Só o tempo esgotado e o teto de bytes das malhas do modelo inteiro
/// param a leitura.
pub(crate) fn gerar(
    texto: &[u8],
    escaneio: &Escaneio,
    opcoes: &Opcoes,
    controle: &Controle<'_>,
    relatorio: &mut Relatorio,
) -> Result<Vec<MalhaLida>, Erro> {
    let esquema = relatorio
        .esquema
        .nome_da_biblioteca()
        .unwrap_or("IFC4")
        .to_string();
    let elementos = Elementos {
        registros: &escaneio.registros,
        produtos: &escaneio.produtos_com_representacao,
        esquema: &esquema,
    };
    let geracao = gerar_interno(texto, &elementos, opcoes, controle, relatorio, None)?;
    Ok(geracao.malhas)
}

/// O que a geração das malhas dos pendentes entrega (ver [`gerar_de_elementos`]).
pub(crate) struct MalhasDeElementos {
    /// As malhas que saíram, uma por elemento.
    pub malhas: Vec<MalhaLida>,
    /// O motivo de cada elemento que falhou (por número de registro).
    pub falhas: HashMap<u32, String>,
    /// Elementos com mais aberturas que `aberturas_maximas_por_hospedeiro`: a malha deles saiu com
    /// o corpo cheio, sem os furos.
    pub sem_vazios: HashSet<u32>,
    /// Os avisos do relatório da geração (o da etapa 0), para a conversão repassar.
    pub avisos: Vec<String>,
}

/// Malhas só dos elementos de `ids` (os pendentes da conversão), com as mesmas contas, limites,
/// cancelamento e teto de memória de [`gerar`]. Devolve também o motivo de cada elemento que
/// falhou (por número de registro), quais saíram sem os furos, e os avisos do relatório da geração.
pub(crate) fn gerar_de_elementos(
    texto: &[u8],
    elementos: &Elementos<'_>,
    opcoes: &Opcoes,
    controle: &Controle<'_>,
    ids: &HashSet<u32>,
) -> Result<MalhasDeElementos, Erro> {
    let mut relatorio = Relatorio::default();
    let geracao = gerar_interno(
        texto,
        elementos,
        opcoes,
        controle,
        &mut relatorio,
        Some(ids),
    )?;
    Ok(MalhasDeElementos {
        malhas: geracao.malhas,
        falhas: geracao.falhas,
        sem_vazios: geracao.sem_vazios,
        avisos: relatorio.avisos,
    })
}

/// O que a geração de malhas produz, além do relatório.
struct Geracao {
    malhas: Vec<MalhaLida>,
    falhas: HashMap<u32, String>,
    sem_vazios: HashSet<u32>,
}

/// A geração de malhas. `filtro` (quando há) restringe os elementos aos de `filtro`; sem ele, são
/// todos os produtos com representação.
fn gerar_interno(
    texto: &[u8],
    elementos: &Elementos<'_>,
    opcoes: &Opcoes,
    controle: &Controle<'_>,
    relatorio: &mut Relatorio,
    filtro: Option<&HashSet<u32>>,
) -> Result<Geracao, Erro> {
    let mut falhas: HashMap<u32, String> = HashMap::new();
    let mut saiu_sem_vazios: HashSet<u32> = HashSet::new();
    let mut decodificador = EntityDecoder::new(texto);
    let escala = escala_de_geometria(&mut decodificador);
    let rtc = rtc_do_modelo(texto, escala, &mut decodificador);
    let roteador = GeometryRouter::with_scale_and_rtc(escala, (rtc[0], rtc[1], rtc[2]));
    // Vazios (aberturas) por elemento hospedeiro, como o `IfcRelVoidsElement` manda; sem vazios,
    // a malha é a do corpo (ver `Opcoes::aplicar_vazios`).
    let vazios = opcoes
        .aplicar_vazios
        .then(|| ifc_lite_geometry::void_index_from_content(texto, &mut decodificador));
    // Hospedeiros com um vão de mais de `ITENS_MAXIMOS_DO_VAO` itens: saem sem os vazios, como os que
    // passam do teto de aberturas (o recorte desse vão custa quase cúbico nos itens).
    let mut hospedeiros_com_vao_pesado: HashSet<u32> = HashSet::new();
    if let Some(indice_vazios) = &vazios {
        for (hospedeiro, aberturas) in indice_vazios {
            if aberturas
                .iter()
                .any(|&vao| itens_do_vao(&mut decodificador, vao) > ITENS_MAXIMOS_DO_VAO)
            {
                hospedeiros_com_vao_pesado.insert(*hospedeiro);
            }
        }
    }
    let teto_saida = opcoes
        .triangulos_maximos_por_objeto
        .saturating_mul(BYTES_POR_TRIANGULO_CONTA);
    let orcamento = opcoes.trabalho_maximo_por_objeto;
    let mut maior_abertura = 0usize;
    let mut maior_saida: u64 = 0;
    let esquema = elementos.esquema;
    let mut malhas = Vec::new();
    let mut triangulos_total: u64 = 0;
    let mut bytes_total: u64 = 0;
    let mut caixa_total: Option<Caixa> = None;

    for (feitos, &indice) in elementos.produtos.iter().enumerate() {
        if feitos % 16 == 0 {
            controle.conferir()?;
        }
        let registro = &elementos.registros[indice];
        if filtro.is_some_and(|ids| !ids.contains(&registro.id)) {
            continue;
        }
        // Com vazios, a abertura não vira malha: o furo já está no hospedeiro, e a caixa da abertura
        // taparia o furo. Sem vazios, ela é uma malha como as outras (ver `Opcoes::aplicar_vazios`).
        if opcoes.aplicar_vazios
            && is_subtype_of_for_schema(esquema, &registro.tipo, "IFCOPENINGELEMENT")
        {
            relatorio.aberturas_nao_geradas += 1;
            continue;
        }
        let entidade = match decodificador.decode_by_id(registro.id) {
            Ok(e) => e,
            Err(e) => {
                let motivo = e.to_string();
                falhas.insert(registro.id, motivo.clone());
                registrar_falha(relatorio, texto, registro, &motivo, motivo.clone());
                continue;
            }
        };
        // Aberturas do elemento: acima do teto, o elemento sai sem os vazios (com aviso no fim).
        let aberturas = vazios
            .as_ref()
            .map_or(0, |indice| indice.get(&registro.id).map_or(0, Vec::len));
        let pesado = hospedeiros_com_vao_pesado.contains(&registro.id);
        let sem_vazios = pesado || aberturas > opcoes.aberturas_maximas_por_hospedeiro;
        if sem_vazios {
            relatorio.elementos_sem_vazios += 1;
            if pesado {
                relatorio.elementos_sem_vazios_por_itens += 1;
            }
            maior_abertura = maior_abertura.max(aberturas);
            saiu_sem_vazios.insert(registro.id);
        }
        let conta = ExecutionAccount::new(ExecutionPolicy::Bounded(ResourceLimits {
            live_bytes: Some(orcamento),
            copy_bytes: Some(orcamento),
            output_bytes: Some(teto_saida),
            work: None,
            occurrences: None,
        }));
        controle.cancelamento.ligar_conta(conta.clone());
        let resultado = conta.scope(|| match &vazios {
            Some(indice_vazios) if !sem_vazios => roteador.process_element_with_voids_parts(
                &entidade,
                &mut decodificador,
                indice_vazios,
            ),
            _ => roteador.process_element_parts(&entidade, &mut decodificador),
        });
        controle.cancelamento.desligar_conta();
        // A saída que a biblioteca contou para este objeto: o pico transitório da montagem (ver
        // `memoria_estimada`). Conta também o objeto recusado, que chegou a ocupar a memória.
        maior_saida = maior_saida.max(conta.usage().output_bytes);
        // Antes de olhar o resultado: a recusa (ou o cancelamento) fica na conta mesmo que a
        // biblioteca tenha engolido o erro e devolvido uma malha parcial.
        if let Err(parada) = conta.check() {
            match parada {
                ProgramStop::Cancelled => return Err(controle.tempo_esgotado()),
                ProgramStop::ResourceRefused(falha) => {
                    let (categoria, motivo) = recusa_do_objeto(&falha, teto_saida, orcamento);
                    falhas.insert(registro.id, motivo.clone());
                    registrar_falha(relatorio, texto, registro, categoria, motivo);
                    continue;
                }
            }
        }
        let partes = match resultado {
            Ok(partes) => partes,
            Err(e) => {
                let motivo = e.to_string();
                falhas.insert(registro.id, motivo.clone());
                registrar_falha(relatorio, texto, registro, &motivo, motivo.clone());
                continue;
            }
        };
        let Some((malha, caixa)) = juntar(&partes, registro.id, &entidade, &registro.tipo, rtc)
        else {
            relatorio.elementos_sem_malha += 1;
            falhas.insert(
                registro.id,
                "a geometria do elemento não tem triângulos".into(),
            );
            continue;
        };
        let triangulos = malha.triangulos() as u64;
        // Teto de triângulos depois de montado (ramo alcançável: ver `tests/limites.rs`). Com
        // menos de 252 bytes de saída por triângulo, como num faceset direto ou num mapeado com
        // vários itens, é ele que pega primeiro, entre 2 e ~3 milhões de triângulos.
        if triangulos > opcoes.triangulos_maximos_por_objeto {
            let motivo = Erro::LimiteExcedido {
                qual: Limite::TriangulosPorObjeto,
                valor: triangulos,
                limite: opcoes.triangulos_maximos_por_objeto,
            }
            .to_string();
            falhas.insert(registro.id, motivo.clone());
            registrar_falha(
                relatorio,
                texto,
                registro,
                Limite::TriangulosPorObjeto.nome(),
                motivo,
            );
            continue;
        }
        let bytes = malha.bytes();
        if bytes_total.saturating_add(bytes) > opcoes.bytes_maximos_malhas {
            return Err(Erro::LimiteExcedido {
                qual: Limite::MemoriaDasMalhas,
                valor: bytes_total.saturating_add(bytes),
                limite: opcoes.bytes_maximos_malhas,
            });
        }
        bytes_total += bytes;
        triangulos_total += triangulos;
        caixa_total = Some(Caixa::uniao(caixa_total, caixa));
        relatorio.elementos_com_malha += 1;
        malhas.push(malha);
    }
    let contados = relatorio.elementos_sem_vazios - relatorio.elementos_sem_vazios_por_itens;
    if contados > 0 {
        relatorio.avisos.push(format!(
            "{contados} elemento(s) com mais de {} aberturas saíram da malha sem os vazios (o maior tinha {maior_abertura}); a malha deles tem o corpo cheio, sem os furos.",
            opcoes.aberturas_maximas_por_hospedeiro
        ));
    }
    if relatorio.elementos_sem_vazios_por_itens > 0 {
        relatorio.avisos.push(format!(
            "{} elemento(s) com um vão de mais de {ITENS_MAXIMOS_DO_VAO} itens saíram da malha sem os vazios; a malha deles tem o corpo cheio, sem os furos.",
            relatorio.elementos_sem_vazios_por_itens
        ));
    }
    relatorio.triangulos_total = triangulos_total;
    relatorio.bytes_malhas = bytes_total;
    relatorio.maior_saida_de_objeto = maior_saida;
    relatorio.caixa_modelo_mm = caixa_total;
    relatorio.escala_metros = decodificador.length_unit_scale();
    Ok(Geracao {
        malhas,
        falhas,
        sem_vazios: saiu_sem_vazios,
    })
}

/// Categoria (para o resumo) e motivo (para o detalhe) de um objeto que a conta recusou. A demanda
/// é o que a conta já tinha somado mais o que este passo pede: o limite é o da dimensão recusada.
fn recusa_do_objeto(
    falha: &ResourceFailure,
    teto_saida: u64,
    orcamento: u64,
) -> (&'static str, String) {
    let demanda = |limite: u64| {
        limite
            .saturating_sub(falha.remaining)
            .saturating_add(falha.requested)
    };
    match falha.dimension {
        Dimension::OutputBytes => {
            let erro = Erro::LimiteExcedido {
                qual: Limite::MemoriaPorObjeto,
                valor: demanda(teto_saida),
                limite: teto_saida,
            };
            (Limite::MemoriaPorObjeto.nome(), erro.to_string())
        }
        Dimension::LiveBytes | Dimension::CopyBytes => {
            let erro = Erro::LimiteExcedido {
                qual: Limite::TrabalhoPorObjeto,
                valor: demanda(orcamento),
                limite: orcamento,
            };
            (Limite::TrabalhoPorObjeto.nome(), erro.to_string())
        }
        outra => (
            "recurso recusado pela biblioteca",
            format!("a biblioteca recusou um recurso do objeto ({outra:?})"),
        ),
    }
}

/// Junta as partes de um elemento numa malha. `None` se não sobrou triângulo.
///
/// O ponto do mundo de um vértice é `origem da parte + posição + RTC`, em metros e f64, vezes 1000
/// (mm). A RTC só entra quando a biblioteca já a subtraiu da parte (`rtc_applied`). Um vértice que
/// não vira ponto finito (em f64, ou em f32 no mundo) é descartado com os triângulos que o usam; os
/// índices dos outros são remapeados. As posições saem em f32 relativas ao centro da caixa do
/// objeto (`origem_mm`): a precisão fica na ordem do tamanho do objeto, não da coordenada.
fn juntar(
    partes: &[Mesh],
    id: u32,
    entidade: &DecodedEntity,
    tipo: &str,
    rtc: [f64; 3],
) -> Option<(MalhaLida, Caixa)> {
    // Ponto do mundo (mm, f64) do vértice, ou `None` se não for finito nem em f64 nem em f32.
    let ponto = |parte: &Mesh, v: &[f32]| -> Option<[f64; 3]> {
        let aplicada = if parte.rtc_applied { rtc } else { [0.0; 3] };
        let p = [0, 1, 2].map(|k| (parte.origin[k] + f64::from(v[k]) + aplicada[k]) * MM_POR_METRO);
        let finito = p.iter().all(|c| c.is_finite() && (*c as f32).is_finite());
        finito.then_some(p)
    };
    // Primeira passada: a caixa do elemento, em f64.
    let mut caixa: Option<Caixa> = None;
    for parte in partes {
        for v in parte.positions.as_chunks::<3>().0 {
            if let Some(p) = ponto(parte, v) {
                caixa = Some(Caixa::uniao(
                    caixa,
                    Caixa {
                        minimo: p,
                        maximo: p,
                    },
                ));
            }
        }
    }
    let caixa = caixa?;
    // Origem da malha: o centro da caixa. Metade da extensão, no máximo: f32 sempre finito.
    let origem = [0, 1, 2].map(|k| (caixa.minimo[k] + caixa.maximo[k]) / 2.0);
    // Segunda passada: posições relativas à origem, normais e triângulos.
    let mut posicoes: Vec<f32> = Vec::new();
    let mut normais: Vec<f32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for parte in partes {
        // Para cada vértice da parte: o índice novo, ou None se ele foi descartado.
        let mut novo: Vec<Option<u32>> = Vec::with_capacity(parte.positions.len() / 3);
        for (i, v) in parte.positions.as_chunks::<3>().0.iter().enumerate() {
            let Some(p) = ponto(parte, v) else {
                novo.push(None);
                continue;
            };
            novo.push(Some((posicoes.len() / 3) as u32));
            posicoes.extend([0, 1, 2].map(|k| (p[k] - origem[k]) as f32));
            // Normais: uma por vértice (se a biblioteca não der, vão zeros).
            match parte.normals.get(3 * i..3 * i + 3) {
                Some(n) => normais.extend_from_slice(n),
                None => normais.extend_from_slice(&[0.0, 0.0, 0.0]),
            }
        }
        for t in parte.indices.as_chunks::<3>().0 {
            let mapeados = [t[0], t[1], t[2]].map(|i| novo.get(i as usize).copied().flatten());
            if let [Some(a), Some(b), Some(c)] = mapeados {
                indices.extend_from_slice(&[a, b, c]);
            }
        }
    }
    if indices.is_empty() {
        return None;
    }
    let global_id = entidade
        .attributes
        .first()
        .and_then(|a| a.as_string())
        .unwrap_or_default()
        .to_string();
    Some((
        MalhaLida {
            id_express: id,
            global_id,
            tipo_ifc: tipo.to_string(),
            origem_mm: origem,
            posicoes,
            normais,
            indices,
            caixa_mm: caixa,
        },
        caixa,
    ))
}

/// Itens do corpo de um vão (`IfcOpeningElement`): os itens de todas as representações do produto.
/// Um registro que não se decodifica conta zero.
fn itens_do_vao(decodificador: &mut EntityDecoder, vao: u32) -> usize {
    let Ok(produto) = decodificador.decode_by_id(vao) else {
        return 0;
    };
    let Some(definicao) = produto.get_ref(6) else {
        return 0;
    };
    let Ok(forma) = decodificador.decode_by_id(definicao) else {
        return 0;
    };
    let representacoes = forma.get_refs(2).unwrap_or_default();
    let mut total = 0usize;
    for rep_id in representacoes {
        if let Ok(rep) = decodificador.decode_by_id(rep_id) {
            total += rep.get_refs(3).map_or(0, |itens| itens.len());
        }
    }
    total
}
