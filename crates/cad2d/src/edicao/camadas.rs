//! Camadas e escala dos tipos de linha (casos C4, C5 e C7 da especificação de comportamento).
//!
//! O programa original não editava camadas; estas regras vêm da especificação de sala limpa
//! (seções 4 e 12):
//!
//! - **C4**: a camada `0` não se apaga nem se renomeia. Camada com entidades não se apaga (a
//!   mensagem diz quantas). A camada `Defpoints` também não se apaga nem se renomeia: é do programa
//!   (as cotas a recriam a cada redesenho; escolha nossa, a especificação não a cita).
//! - **C5**: a camada atual não se congela (nem se apaga). A camada atual é
//!   [`Documento2D::camada_atual`] (`None` = a `0`); congelada não pode ser a atual.
//! - **C7**: a escala global dos tipos de linha (`$LTSCALE`) zero, negativa ou que não é finita é
//!   recusada.
//!
//! Renomear leva junto tudo o que cita a camada pelo nome: as entidades do modelo, das folhas e dos
//! blocos, os atributos das inserções, a camada atual e as camadas congeladas por janela do papel.

use modelo::{Documento2D, Entidade2D, Forma2D, mesmo_nome};

use super::{Recusa, ResultadoEdicao};

const CAMADA_DE_COTAS: &str = "Defpoints";

fn tem_caractere_proibido(nome: &str) -> bool {
    nome.chars()
        .any(|c| c.is_control() || "<>/\\\":;?*|=`".contains(c))
}

/// Todas as entidades do documento (modelo, blocos e folhas), para mudar.
fn para_cada_entidade_mut(documento: &mut Documento2D, mut f: impl FnMut(&mut Entidade2D)) {
    let blocos = documento.blocos.iter_mut().map(|b| &mut b.entidades);
    let folhas = documento.folhas.iter_mut().map(|fl| &mut fl.entidades);
    for lista in std::iter::once(&mut documento.modelo)
        .chain(blocos)
        .chain(folhas)
    {
        lista.iter_mut().for_each(&mut f);
    }
}

/// Quantas entidades (e atributos de inserção) usam a camada.
fn usos_da_camada(documento: &Documento2D, nome: &str) -> usize {
    documento
        .listas()
        .flat_map(<[Entidade2D]>::iter)
        .map(|e| {
            let propria = usize::from(mesmo_nome(&e.comuns.camada, nome));
            let atributos = match &e.forma {
                Forma2D::Insercao(i) => i
                    .atributos
                    .iter()
                    .filter(|a| mesmo_nome(&a.comuns.camada, nome))
                    .count(),
                _ => 0,
            };
            propria + atributos
        })
        .sum()
}

/// Apaga a camada. Recusa: a `0`, a `Defpoints`, a que não existe, a atual e a que tem entidades
/// (com a contagem). As camadas congeladas por janela do papel que citam o nome perdem a citação.
pub fn apagar_camada(documento: &mut Documento2D, nome: &str) -> ResultadoEdicao {
    if mesmo_nome(nome, "0") {
        return ResultadoEdicao::recusado(Recusa::CamadaZero);
    }
    let Some(posicao) = documento
        .camadas
        .iter()
        .position(|c| mesmo_nome(&c.nome, nome))
    else {
        return ResultadoEdicao::recusado(Recusa::CamadaInexistente {
            nome: nome.to_owned(),
        });
    };
    let nome_da_tabela = documento.camadas[posicao].nome.clone();
    if mesmo_nome(&nome_da_tabela, CAMADA_DE_COTAS) {
        return ResultadoEdicao::recusado(Recusa::CamadaReservada);
    }
    if mesmo_nome(&nome_da_tabela, documento.nome_da_camada_atual()) {
        return ResultadoEdicao::recusado(Recusa::CamadaAtual {
            nome: nome_da_tabela,
        });
    }
    let entidades = usos_da_camada(documento, &nome_da_tabela);
    if entidades > 0 {
        return ResultadoEdicao::recusado(Recusa::CamadaEmUso {
            nome: nome_da_tabela,
            entidades,
        });
    }
    documento.camadas.remove(posicao);
    // A janela do papel que congelava a camada só pelo nome não tem mais o que citar.
    let mut r = ResultadoEdicao::feito();
    for folha in &mut documento.folhas {
        for e in &mut folha.entidades {
            if let Forma2D::Janela(j) = &mut e.forma
                && j.congela_camada(&nome_da_tabela)
            {
                j.camadas_congeladas
                    .retain(|c| !mesmo_nome(c, &nome_da_tabela));
                r.ids_afetados.push(e.id);
            }
        }
    }
    r
}

/// Renomeia a camada e tudo o que a cita pelo nome (ver o módulo). Recusa: a `0`, a `Defpoints` (e
/// o nome `Defpoints` para outra camada), a que não existe, nome vazio ou com caractere que o DXF não aceita (`< > / \ " : ; ? * | = ` e
/// controle) e nome de outra camada (sem diferença de maiúsculas). Trocar só as maiúsculas da
/// própria camada vale.
pub fn renomear_camada(documento: &mut Documento2D, nome: &str, novo: &str) -> ResultadoEdicao {
    if mesmo_nome(nome, "0") {
        return ResultadoEdicao::recusado(Recusa::CamadaZero);
    }
    let Some(posicao) = documento
        .camadas
        .iter()
        .position(|c| mesmo_nome(&c.nome, nome))
    else {
        return ResultadoEdicao::recusado(Recusa::CamadaInexistente {
            nome: nome.to_owned(),
        });
    };
    let antigo = documento.camadas[posicao].nome.clone();
    if mesmo_nome(&antigo, CAMADA_DE_COTAS) {
        return ResultadoEdicao::recusado(Recusa::CamadaReservada);
    }
    let novo = novo.trim();
    if novo.is_empty() || tem_caractere_proibido(novo) {
        return ResultadoEdicao::recusado(Recusa::NomeDeCamadaInvalido);
    }
    // `Defpoints` também não é nome novo: a camada do usuário viraria a do programa (as cotas a
    // redesenham sem imprimir) e não se poderia mais renomeá-la de volta (M4 da revisão do PR 34).
    if mesmo_nome(novo, CAMADA_DE_COTAS) {
        return ResultadoEdicao::recusado(Recusa::CamadaReservada);
    }
    let outra_com_o_nome = documento
        .camadas
        .iter()
        .enumerate()
        .any(|(k, c)| k != posicao && mesmo_nome(&c.nome, novo));
    if outra_com_o_nome || (mesmo_nome(novo, "0")) {
        return ResultadoEdicao::recusado(Recusa::NomeDeCamadaJaExiste {
            nome: novo.to_owned(),
        });
    }
    if antigo == novo {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    let era_a_atual = mesmo_nome(&antigo, documento.nome_da_camada_atual());
    let mut r = ResultadoEdicao::feito();
    let mut afetadas = Vec::new();
    para_cada_entidade_mut(documento, |e| {
        let mut mudou = false;
        if mesmo_nome(&e.comuns.camada, &antigo) {
            e.comuns.camada = novo.to_owned();
            mudou = true;
        }
        match &mut e.forma {
            Forma2D::Insercao(i) => {
                for a in &mut i.atributos {
                    if mesmo_nome(&a.comuns.camada, &antigo) {
                        a.comuns.camada = novo.to_owned();
                        mudou = true;
                    }
                }
            }
            Forma2D::Janela(j) => {
                for c in &mut j.camadas_congeladas {
                    if mesmo_nome(c, &antigo) {
                        *c = novo.to_owned();
                        mudou = true;
                    }
                }
            }
            _ => {}
        }
        if mudou {
            afetadas.push(e.id);
        }
    });
    documento.camadas[posicao].nome = novo.to_owned();
    if era_a_atual {
        documento.camada_atual = Some(novo.to_owned());
    }
    r.ids_afetados = afetadas;
    r
}

/// Congela (`congelar == true`) ou descongela a camada. A camada atual não se congela. Já estar
/// no estado pedido não muda nada.
pub fn congelar_camada(documento: &mut Documento2D, nome: &str, congelar: bool) -> ResultadoEdicao {
    let atual = documento.nome_da_camada_atual().to_owned();
    let Some(camada) = documento.camada_mut(nome) else {
        return ResultadoEdicao::recusado(Recusa::CamadaInexistente {
            nome: nome.to_owned(),
        });
    };
    if congelar && mesmo_nome(&camada.nome, &atual) {
        return ResultadoEdicao::recusado(Recusa::CamadaAtual {
            nome: camada.nome.clone(),
        });
    }
    if camada.congelada == congelar {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    camada.congelada = congelar;
    ResultadoEdicao::feito()
}

/// Escolhe a camada atual. Recusa a que não existe e a congelada. A `0` volta o campo a `None`.
pub fn definir_camada_atual(documento: &mut Documento2D, nome: &str) -> ResultadoEdicao {
    let Some(camada) = documento.camada(nome) else {
        return ResultadoEdicao::recusado(Recusa::CamadaInexistente {
            nome: nome.to_owned(),
        });
    };
    if camada.congelada {
        return ResultadoEdicao::recusado(Recusa::CamadaCongelada {
            nome: camada.nome.clone(),
        });
    }
    let nome_da_tabela = camada.nome.clone();
    if mesmo_nome(&nome_da_tabela, documento.nome_da_camada_atual()) {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    documento.camada_atual = if mesmo_nome(&nome_da_tabela, "0") {
        None
    } else {
        Some(nome_da_tabela)
    };
    ResultadoEdicao::feito()
}

/// Muda a escala global dos tipos de linha (`$LTSCALE`). Recusa zero, negativa e a que não é finita.
pub fn definir_escala_tipos_linha(documento: &mut Documento2D, escala: f64) -> ResultadoEdicao {
    if !escala.is_finite() || escala <= 0.0 {
        return ResultadoEdicao::recusado(Recusa::EscalaInvalida);
    }
    if documento.escala_tipos_linha == escala {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    documento.escala_tipos_linha = escala;
    ResultadoEdicao::feito()
}
