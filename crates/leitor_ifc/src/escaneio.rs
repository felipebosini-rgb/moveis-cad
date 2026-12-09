//! Escaneamento rápido do texto STEP, antes de qualquer decodificação: registros, tipos,
//! produtos com representação, limite de entidades e profundidade das referências.
//!
//! Tudo aqui é iterativo (sem recursão), para uma cadeia de referências de milhões de elementos
//! não estourar a pilha. Strings entre aspas são puladas ao procurar `#n`, para um texto como
//! `'parede #3'` não virar uma referência falsa.

use ifc_lite_core::{EntityScanner, is_subtype_of_for_schema, nth_attribute_is_present, slot};

use crate::Controle;
use crate::erro::{Erro, Limite};
use crate::formato::Cabecalho;
use crate::opcoes::Opcoes;

/// Um registro `#n=TIPO(...);` do arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Registro {
    /// Número do registro (`n` em `#n`).
    pub id: u32,
    /// Nome do tipo, como está no arquivo.
    pub tipo: String,
    /// Posição do `#` inicial, no texto.
    pub inicio: usize,
    /// Posição logo depois do `;` final (ou do fim do texto, se o arquivo acabou no meio).
    pub fim: usize,
}

/// Resultado do escaneamento.
#[derive(Debug)]
pub(crate) struct Escaneio {
    /// Registros, na ordem do arquivo.
    pub registros: Vec<Registro>,
    /// Índices (em `registros`) dos elementos de construção: `IfcProduct` com `Representation`.
    pub produtos_com_representacao: Vec<usize>,
    /// Maior cadeia de referências encadeadas.
    pub profundidade: u32,
    /// Quantas referências apontaram para um registro ainda em aberto (ciclo).
    pub ciclos: usize,
}

/// Escaneia o texto. Confere o limite de entidades antes de devolver (o escaneamento é barato e
/// o limite protege a decodificação e a geometria, que vêm depois).
pub(crate) fn escanear(
    texto: &[u8],
    cabecalho: Cabecalho,
    opcoes: &Opcoes,
    controle: &Controle<'_>,
) -> Result<Escaneio, Erro> {
    if !cabecalho.tem_dados {
        return Err(Erro::Corrompido {
            detalhe: "sem seção DATA".into(),
        });
    }
    let mut registros: Vec<Registro> = Vec::new();
    let mut leitor = EntityScanner::new(texto);
    while let Some((id, tipo, inicio, fim)) = leitor.next_entity() {
        if registros.len() >= opcoes.entidades_maximas {
            return Err(Erro::LimiteExcedido {
                qual: Limite::Entidades,
                valor: registros.len() as u64 + 1,
                limite: opcoes.entidades_maximas as u64,
            });
        }
        if registros.len().is_multiple_of(65_536) {
            controle.conferir()?;
        }
        registros.push(Registro {
            id,
            tipo: tipo.to_string(),
            inicio,
            fim,
        });
    }
    if registros.is_empty() {
        return Err(Erro::Corrompido {
            detalhe: "nenhum registro de entidade na seção DATA".into(),
        });
    }

    // Elementos de construção: subtipos de IfcProduct com o atributo Representation preenchido.
    let mut produtos_com_representacao = Vec::new();
    if let Some(esquema) = cabecalho.esquema.nome_da_biblioteca() {
        let indice_representacao = slot::IfcProduct::REPRESENTATION.index();
        for (indice, registro) in registros.iter().enumerate() {
            if !is_subtype_of_for_schema(esquema, &registro.tipo, "IFCPRODUCT") {
                continue;
            }
            if nth_attribute_is_present(&texto[registro.inicio..registro.fim], indice_representacao)
            {
                produtos_com_representacao.push(indice);
            }
        }
    }

    let (profundidade, ciclos) = profundidade_das_referencias(
        texto,
        &registros,
        opcoes.profundidade_maxima_referencias,
        controle,
    )?;

    Ok(Escaneio {
        registros,
        produtos_com_representacao,
        profundidade,
        ciclos,
    })
}

/// Chama `f` com cada `#n` que aparece no registro, fora de strings e sem o `#n=` inicial.
pub(crate) fn para_cada_referencia(registro: &[u8], mut f: impl FnMut(u32)) {
    // Pula o `#n=` do começo: o número do próprio registro não é referência.
    let mut i = registro
        .iter()
        .position(|&b| b == b'=')
        .map_or(0, |p| p + 1);
    let mut em_texto = false;
    while i < registro.len() {
        let b = registro[i];
        if em_texto {
            if b == b'\'' {
                em_texto = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => em_texto = true,
            b'#' => {
                let mut j = i + 1;
                let mut valor: u64 = 0;
                let mut digitos = 0;
                while j < registro.len() && registro[j].is_ascii_digit() {
                    valor = valor
                        .saturating_mul(10)
                        .saturating_add(u64::from(registro[j] - b'0'));
                    digitos += 1;
                    j += 1;
                }
                if digitos > 0 && valor <= u64::from(u32::MAX) {
                    f(valor as u32);
                }
                i = j;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
}

/// Maior cadeia de referências e número de ciclos. DFS iterativo com memória por registro
/// (cada um é visitado uma vez). Uma referência a um registro ainda aberto é um ciclo: conta, e
/// não entra na profundidade. Referências a registros inexistentes são ignoradas.
fn profundidade_das_referencias(
    texto: &[u8],
    registros: &[Registro],
    maximo: u32,
    controle: &Controle<'_>,
) -> Result<(u32, usize), Erro> {
    const ABERTO: u32 = u32::MAX;
    // Índice por número do registro, para resolver `#n` em O(log n).
    let mut por_id: Vec<(u32, usize)> = registros
        .iter()
        .enumerate()
        .map(|(i, r)| (r.id, i))
        .collect();
    por_id.sort_unstable();
    let resolver = |id: u32| -> Option<usize> {
        por_id
            .binary_search_by(|(x, _)| x.cmp(&id))
            .ok()
            .map(|p| por_id[p].1)
    };

    let mut memo = vec![0u32; registros.len()];
    let mut ciclos = 0usize;
    let mut maior = 0u32;
    // Cada quadro: (registro, filhos, próximo filho, maior profundidade dos filhos).
    let mut pilha: Vec<(usize, Vec<usize>, usize, u32)> = Vec::new();
    let filhos_de = |indice: usize| -> Vec<usize> {
        let r = &registros[indice];
        let mut filhos = Vec::new();
        para_cada_referencia(&texto[r.inicio..r.fim], |id| {
            if let Some(f) = resolver(id) {
                filhos.push(f);
            }
        });
        filhos
    };

    for raiz in 0..registros.len() {
        if memo[raiz] != 0 {
            continue;
        }
        memo[raiz] = ABERTO;
        pilha.push((raiz, filhos_de(raiz), 0, 0));
        conferir_pilha(pilha.len(), maximo)?;
        let mut feitos = 0usize;
        while let Some(topo) = pilha.len().checked_sub(1) {
            feitos += 1;
            if feitos.is_multiple_of(65_536) {
                controle.conferir()?;
            }
            let proximo = {
                let quadro = &mut pilha[topo];
                if quadro.2 < quadro.1.len() {
                    let filho = quadro.1[quadro.2];
                    quadro.2 += 1;
                    Some(filho)
                } else {
                    None
                }
            };
            match proximo {
                Some(filho) => match memo[filho] {
                    ABERTO => ciclos += 1,
                    0 => {
                        memo[filho] = ABERTO;
                        let f = filhos_de(filho);
                        pilha.push((filho, f, 0, 0));
                        conferir_pilha(pilha.len(), maximo)?;
                    }
                    d => pilha[topo].3 = pilha[topo].3.max(d),
                },
                None => {
                    let (indice, _, _, melhor) = pilha.pop().expect("quadro existe");
                    let profundidade = melhor + 1;
                    if profundidade > maximo {
                        return Err(Erro::LimiteExcedido {
                            qual: Limite::ProfundidadeReferencias,
                            valor: u64::from(profundidade),
                            limite: u64::from(maximo),
                        });
                    }
                    memo[indice] = profundidade;
                    maior = maior.max(profundidade);
                    if let Some(pai) = pilha.last_mut() {
                        pai.3 = pai.3.max(profundidade);
                    }
                }
            }
        }
    }
    Ok((maior, ciclos))
}

/// Cada quadro da pilha é um nível de referência: a pilha passar do máximo já é o limite, sem
/// esperar a cadeia inteira (uma cadeia de milhões de níveis não chega a ocupar memória demais).
fn conferir_pilha(niveis: usize, maximo: u32) -> Result<(), Erro> {
    if niveis as u64 > u64::from(maximo) {
        return Err(Erro::LimiteExcedido {
            qual: Limite::ProfundidadeReferencias,
            valor: niveis as u64,
            limite: u64::from(maximo),
        });
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn referencias_pulam_strings_e_o_proprio_numero() {
        let mut achadas = Vec::new();
        para_cada_referencia(b"#7=IFCX('parede #3',#4,(#5,#6),$);", |id| achadas.push(id));
        assert_eq!(achadas, vec![4, 5, 6]);
    }
}
