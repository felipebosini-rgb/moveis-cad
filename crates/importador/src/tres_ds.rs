//! Leitura de arquivos 3DS (3D Studio).
//!
//! [`ler_3ds`] recebe os bytes de um arquivo `.3ds` e devolve uma [`Cena`] (o tipo comum
//! a todos os formatos, veja [`crate::cena`]): um nó por objeto com malha, as malhas de
//! triângulos, os materiais, as texturas e, para cada nó, a medição de chapa (e a dos
//! corpos soltos quando o objeto traz mais de um painel).
//!
//! # O formato
//!
//! O arquivo é uma árvore de blocos: identificador (u16) e tamanho (u32, em
//! little-endian, contando os 6 bytes do cabeçalho). O bloco principal `0x4D4D` contém o
//! editor 3D (`0x3D3D`), com a escala mestre, os materiais (`0xAFFF`) e os objetos
//! (`0x4000`, com nome terminado em zero e, no caso de malhas, um bloco `0x4100` com
//! vértices `0x4110`, faces `0x4120`, material das faces `0x4130` e UVs `0x4140`), e o
//! keyframer (`0xB000`), de onde sai a hierarquia. Blocos desconhecidos, luzes, câmeras,
//! grupos de suavização e trilhas de animação são pulados.
//!
//! # Decisões
//!
//! - **Os vértices do 3DS já estão em coordenadas do mundo.** Cada objeto vira um nó
//!   com matriz identidade, e os vértices ficam como estão. A matriz local do bloco
//!   `0x4160` não é aplicada: fica em [`crate::cena::No::extras`] (chave
//!   `matriz_local_3ds`, 12 números: colunas do eixo X, Y, Z e depois a origem).
//! - **Unidade:** o 3DS não informa a unidade de forma confiável.
//!   [`Cena::mm_por_unidade`] vale [`Opcoes::mm_por_unidade_padrao`] e
//!   [`Cena::unidade_informada`] é falso. A escala mestre (`0x0100`) vai em
//!   [`Cena::extras`] como `{"escala_mestre": x}`, sem ser aplicada, e gera um aviso
//!   quando é diferente de 1. O eixo para cima é Z.
//! - **Hierarquia:** o keyframer só é usado para dizer quem é pai de quem (e para dar
//!   nós sem malha, os `$$$DUMMY`, que usam o nome do bloco `0xB011`). Como os vértices
//!   já estão no mundo, a hierarquia não muda nenhuma medida. Se algum objeto é citado
//!   mais de uma vez (instâncias), se há pai inexistente, ciclo, número de nó repetido ou
//!   nomes de objeto repetidos, a hierarquia é ignorada (todos raízes) e a cena traz um
//!   aviso. Objetos que o keyframer não cita ficam na raiz. Para cada objeto citado mais
//!   de uma vez há um aviso próprio (`O objeto "X" aparece N vezes no arquivo (cópias),
//!   mas só uma foi lida...`): as cópias não viram nós, então a lista de peças pode
//!   estar incompleta.
//! - **Materiais:** vêm de `0xAFFF` (cor difusa, transparência e arquivo de textura).
//!   Cada face leva o material do bloco `0x4130` (a última ocorrência vale); faces sem
//!   material ficam sem (assim como as de um material que o arquivo não define, com um
//!   aviso). As texturas não são abertas: só o nome do arquivo é registrado
//!   em [`Cena::texturas`].
//! - **UVs:** como no `.glb`, um triângulo só leva `uvs` quando o material tem
//!   textura, o bloco `0x4140` tem um par por vértice e a textura não muda a direção de
//!   U (escala diferente entre U e V, escala negativa ou nula, ou rotação). Senão
//!   `uvs` fica `None`, e o veio não é deduzido. Os UVs são passados como estão no
//!   arquivo (a direção de V não importa para o veio).
//! - Mais de um bloco `0x4100` por objeto: as malhas são somadas no mesmo nó (os índices
//!   de cada bloco valem para os vértices do próprio bloco). Malha sem faces não é
//!   guardada, e um objeto sem nenhuma malha com faces não vira nó.
//!
//! # O que é recusado
//!
//! Face com índice de vértice fora do intervalo, vértice não finito, bloco com tamanho
//! impossível (menor que 6, maior que o bloco que o contém), contagem maior que o
//! conteúdo do bloco, nome sem o byte zero final, bloco de vértices, faces ou UVs
//! repetido na mesma malha, e arquivo cujo bloco principal declara mais bytes do que o
//! arquivo tem. Bytes depois do fim do bloco principal, e menos de 6 bytes soltos no
//! fim de um bloco (preenchimento), são ignorados, com aviso. Também só geram aviso (e
//! não derrubam o arquivo) o material de face que o arquivo não define (as faces ficam
//! sem material) e o índice de face fora do intervalo no bloco `0x4130` (a entrada é
//! ignorada).
//!
//! # Segurança contra arquivos corrompidos
//!
//! Todo tamanho e contagem é conferido contra o bloco que o contém antes de qualquer
//! alocação; o arquivo tem uma estrutura de profundidade fixa e é percorrido por
//! laços, sem recursão; a hierarquia é resolvida em tempo linear, sem recursão; e os
//! [`crate::cena::Limites`] cortam arquivos grandes demais. `max_nos` vale, durante a
//! leitura (antes de montar a cena), para o número de objetos com faces, de nós do
//! keyframer e de materiais (e portanto de texturas, que são no máximo uma por
//! material).

mod blocos;
mod erro;
mod hierarquia;
mod malha;
mod material;

pub use erro::Erro3ds;

use crate::Acompanhamento;
use crate::cena::{
    Cena, CenaBruta, Eixo, ErroCena, Formato, Malha, Material, NoBruto, Opcoes, Textura, matriz,
    montar_acompanhado,
};
use crate::cena::{CodigoDeOcorrencia, Ocorrencia};
use crate::recursos::Recursos;
use blocos::{Blocos, EDITOR, ESCALA_MESTRE, KEYFRAMER, MATERIAL, OBJETO, PRINCIPAL};
use hierarquia::{Keyframer, resolver};
use malha::{Observacoes, Orcamento};
use serde_json::json;
use std::cell::Cell;
use std::collections::HashMap;

/// Lê um arquivo 3DS (3D Studio) a partir dos seus bytes.
///
/// `recursos` dá as imagens das texturas (pelo nome que o arquivo traz, em
/// [`Cena::texturas`]); sem a imagem, o material vale só a cor. Devolve a cena com a medição de chapa de cada nó com malha
/// (e dos corpos soltos). Para bytes corrompidos o resultado é um [`Erro3ds`], não um
/// pânico. Veja os detalhes e decisões na documentação do módulo.
pub fn ler_3ds(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, Erro3ds> {
    ler_3ds_acompanhado(bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_3ds`], com cancelamento e progresso de `acomp` (veja [`crate::Acompanhamento`]).
pub fn ler_3ds_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, Erro3ds> {
    let limites = &opcoes.limites;
    if bytes.len() > limites.tamanho_max_bytes {
        return Err(ErroCena::LimiteExcedido {
            limite: "o tamanho do arquivo, em bytes,",
            valor: bytes.len() as u64,
            maximo: limites.tamanho_max_bytes as u64,
        }
        .into());
    }
    let mm_por_unidade = opcoes.mm_por_unidade_padrao;
    if !(mm_por_unidade.is_finite() && mm_por_unidade > 0.0) {
        return Err(ErroCena::ValorNaoFinito {
            onde: "a unidade padrão (mm_por_unidade_padrao precisa ser finita e maior que zero)"
                .to_string(),
        }
        .into());
    }

    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    acomp.etapa("Lendo o arquivo", 0);
    let mut avisos: Vec<String> = Vec::new();
    let soltos = Cell::new(0usize);
    let principal = bloco_principal(bytes, &soltos, &mut avisos)?;

    let mut escala_mestre: Option<f32> = None;
    let mut materiais_lidos = Vec::new();
    let mut objetos = Vec::new();
    let mut keyframer = Keyframer::default();
    let mut orcamento = Orcamento {
        lidos: 0,
        maximo: limites.max_triangulos_lidos,
    };
    for filho in principal.filhos() {
        if acomp.cancelado() {
            return Err(ErroCena::Cancelado.into());
        }
        let filho = filho?;
        match filho.id {
            EDITOR => {
                for item in filho.filhos() {
                    if acomp.cancelado() {
                        return Err(ErroCena::Cancelado.into());
                    }
                    let item = item?;
                    match item.id {
                        ESCALA_MESTRE if escala_mestre.is_none() => {
                            escala_mestre = Some(item.leitor().f32()?);
                        }
                        MATERIAL => {
                            conferir_limite(
                                "o número de materiais",
                                materiais_lidos.len(),
                                limites.max_nos,
                            )?;
                            materiais_lidos.push(material::ler_material(&item)?);
                        }
                        OBJETO => {
                            let objeto = malha::ler_objeto(&item, &mut orcamento)?;
                            if !objeto.malhas.is_empty() {
                                conferir_limite("o número de nós", objetos.len(), limites.max_nos)?;
                                objetos.push(objeto);
                            }
                        }
                        _ => {}
                    }
                }
            }
            KEYFRAMER => keyframer.ler(&filho, limites.max_nos)?,
            _ => {}
        }
    }

    // Materiais e texturas (uma textura por material que tem arquivo de textura).
    let mut materiais = Vec::with_capacity(materiais_lidos.len());
    let mut texturas = Vec::new();
    let mut texturas_sem_u = 0usize;
    for m in &materiais_lidos {
        let textura_cor_base = m.textura.as_ref().map(|arquivo| {
            texturas.push(Textura {
                nome: None,
                arquivo: Some(arquivo.clone()),
                bytes: None,
            });
            texturas.len() - 1
        });
        if m.textura.is_some() && !m.u_confiavel {
            texturas_sem_u += 1;
        }
        let opacidade = if m.alfa.is_finite() {
            m.alfa.clamp(0.0, 1.0)
        } else {
            1.0
        };
        materiais.push(Material {
            nome: m.nome.clone(),
            cor_base: [m.cor[0], m.cor[1], m.cor[2], m.alfa],
            textura_cor_base,
            opacidade,
            vidro: false,
            extras: None,
        });
    }
    match texturas_sem_u {
        0 => {}
        1 => avisos.push(
            "1 textura de material tem escala diferente entre U e V, escala negativa ou \
             rotação; o veio dela não foi deduzido."
                .to_string(),
        ),
        n => avisos.push(format!(
            "{n} texturas de materiais têm escala diferente entre U e V, escala negativa ou \
             rotação; o veio delas não foi deduzido."
        )),
    }

    // Malhas e nós dos objetos.
    let mut por_nome: HashMap<&str, usize> = HashMap::new();
    for (i, m) in materiais_lidos.iter().enumerate() {
        if let Some(nome) = m.nome.as_deref() {
            por_nome.entry(nome).or_insert(i);
        }
    }
    let mut observacoes = Observacoes::default();
    let mut malhas = Vec::with_capacity(objetos.len());
    let mut nos: Vec<NoBruto> = Vec::with_capacity(objetos.len());
    acomp.etapa("Lendo malhas", objetos.len() as u64);
    for (indice, objeto) in objetos.iter().enumerate() {
        if acomp.cancelado() {
            return Err(ErroCena::Cancelado.into());
        }
        acomp.avancar(indice as u64);
        let mut triangulos = Vec::new();
        for m in &objeto.malhas {
            triangulos.extend(malha::para_triangulos(
                &objeto.nome,
                m,
                &materiais_lidos,
                &por_nome,
                &mut observacoes,
            )?);
        }
        let extras = objeto
            .malhas
            .iter()
            .find_map(|m| m.matriz)
            .map(|m| json!({ "matriz_local_3ds": m }));
        malhas.push(Malha {
            nome: Some(objeto.nome.clone()),
            triangulos,
            extras: None,
        });
        nos.push(NoBruto {
            nome: Some(objeto.nome.clone()),
            filhos: Vec::new(),
            matriz_local: matriz::IDENTIDADE,
            malha: Some(indice),
            extras,
        });
    }
    if observacoes.materiais_inexistentes > 0 {
        let n = observacoes.materiais_inexistentes;
        avisos.push(if n == 1 {
            "1 grupo de faces usa um material que não existe no arquivo; essas faces ficaram \
             sem material."
                .to_string()
        } else {
            format!(
                "{n} grupos de faces usam materiais que não existem no arquivo; essas faces \
                 ficaram sem material."
            )
        });
    }
    if observacoes.faces_inexistentes > 0 {
        let n = observacoes.faces_inexistentes;
        avisos.push(if n == 1 {
            "1 entrada de material de faces aponta para uma face que não existe e foi \
             ignorada."
                .to_string()
        } else {
            format!(
                "{n} entradas de material de faces apontam para faces que não existem e foram \
                 ignoradas."
            )
        });
    }
    if observacoes.uvs_incompativeis > 0 {
        avisos.push(format!(
            "{} coordenadas de textura que não combinam com os vértices; elas foram ignoradas.",
            plural_tem(observacoes.uvs_incompativeis)
        ));
    }

    // Hierarquia do keyframer.
    let nomes_dos_objetos: Vec<&str> = objetos.iter().map(|o| o.nome.as_str()).collect();
    for (nome, vezes) in keyframer.instancias(&nomes_dos_objetos) {
        avisos.push(format!(
            "O objeto \"{nome}\" aparece {vezes} vezes no arquivo (cópias), mas só uma foi \
             lida; a lista de peças pode estar incompleta."
        ));
    }
    let mut pais: Vec<Option<usize>> = vec![None; nos.len()];
    if !keyframer.vazio() {
        match resolver(&nomes_dos_objetos, &keyframer) {
            Ok(plano) => {
                for nome in plano.nomes_extras {
                    nos.push(NoBruto {
                        nome: Some(nome),
                        filhos: Vec::new(),
                        matriz_local: matriz::IDENTIDADE,
                        malha: None,
                        extras: None,
                    });
                }
                pais = plano.pais;
            }
            Err(motivo) => avisos.push(format!(
                "A hierarquia entre os objetos foi ignorada, e todos ficam na raiz: {motivo}."
            )),
        }
    }
    let mut raizes = Vec::new();
    for (no, pai) in pais.iter().enumerate() {
        match pai {
            Some(p) => {
                if let Some(pai) = nos.get_mut(*p) {
                    pai.filhos.push(no);
                }
            }
            None => raizes.push(no),
        }
    }

    // A escala mestre é só registrada.
    let mut extras = None;
    if let Some(escala) = escala_mestre.filter(|e| e.is_finite()) {
        extras = Some(json!({ "escala_mestre": f64::from(escala) }));
        if (escala - 1.0).abs() > 1e-6 {
            avisos.push(format!(
                "O arquivo traz escala mestre {escala}, que não foi aplicada: as medidas \
                 valem na unidade escolhida nas opções."
            ));
        }
    }

    match soltos.get() {
        0 => {}
        1 => avisos.push(
            "1 bloco do arquivo termina com bytes soltos (menos de 6 bytes), que foram \
             ignorados."
                .to_string(),
        ),
        n => avisos.push(format!(
            "{n} blocos do arquivo terminam com bytes soltos (menos de 6 bytes), que foram \
             ignorados."
        )),
    }

    // O 3DS põe a origem da textura embaixo; a cena usa a do glTF (em cima).
    crate::cena::inverter_v_dos_uvs(&mut malhas);
    let mut orcamento = limites.tamanho_max_bytes.saturating_sub(bytes.len());
    let mut ocorrencias = Vec::new();
    for (i, m) in materiais.iter().enumerate() {
        if m.opacidade < 0.99 {
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::TransparenciaNoMaterial,
                no: None,
                quantidade: 1,
                dados: Some(serde_json::json!({
                    "material": i,
                    "opacidade": m.opacidade,
                })),
            });
        }
    }
    crate::imagens::carregar_arquivos(
        &mut texturas,
        recursos,
        &mut orcamento,
        &mut avisos,
        &mut ocorrencias,
    );

    let bruta = CenaBruta {
        formato: Formato::TresDs,
        nos,
        raizes,
        malhas,
        materiais,
        texturas,
        mm_por_unidade,
        unidade_informada: false,
        eixo_para_cima: Eixo::Z,
        avisos,
        ocorrencias,
        gerador: None,
        extras,
    };
    Ok(montar_acompanhado(bruta, opcoes, acomp)?)
}

/// Confere o cabeçalho e devolve o bloco principal (`0x4D4D`). Bytes depois do fim dele
/// são ignorados, com aviso.
fn bloco_principal<'a>(
    bytes: &'a [u8],
    soltos: &'a Cell<usize>,
    avisos: &mut Vec<String>,
) -> Result<blocos::Bloco<'a>, Erro3ds> {
    if bytes.len() < blocos::TAMANHO_CABECALHO {
        return Err(Erro3ds::CabecalhoInvalido(
            "o arquivo é menor que o cabeçalho de 6 bytes",
        ));
    }
    if bytes.get(..2) != Some(PRINCIPAL.to_le_bytes().as_slice()) {
        return Err(Erro3ds::CabecalhoInvalido(
            "o arquivo não começa com a assinatura do bloco principal do 3DS (4D 4D)",
        ));
    }
    let mut blocos = Blocos::novo(bytes, 0, soltos);
    let principal = blocos.next().ok_or(Erro3ds::CabecalhoInvalido(
        "o arquivo é menor que o cabeçalho de 6 bytes",
    ))??;
    let sobra = blocos.resto().len();
    if sobra > 0 {
        avisos.push(format!(
            "{sobra} bytes depois do fim do bloco principal foram ignorados."
        ));
    }
    Ok(principal)
}

/// Erro se já há `atuais` itens e o máximo é `maximo` (cabe só até `maximo`).
fn conferir_limite(limite: &'static str, atuais: usize, maximo: usize) -> Result<(), Erro3ds> {
    if atuais >= maximo {
        return Err(ErroCena::LimiteExcedido {
            limite,
            valor: atuais as u64 + 1,
            maximo: maximo as u64,
        }
        .into());
    }
    Ok(())
}

fn plural_tem(n: usize) -> String {
    if n == 1 {
        "1 objeto tem".to_string()
    } else {
        format!("{n} objetos têm")
    }
}
