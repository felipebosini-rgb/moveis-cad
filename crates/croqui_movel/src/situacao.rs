//! A situação do móvel para o painel da parede, e os móveis encostados nesta parede que a vista não
//! mostra. Só lê: [`situacao_do_movel`] roda o motor (`PrevisaoDoMotor`) sem gravar nada, e
//! [`encostados_fora`] confere a face como [`moveis_da_face`] faz.

use std::collections::BTreeSet;

use chapas::verificacao::PrevisaoDeChaves;
use chapas::{CodigoPendencia, Pendencia, PrevisaoDoMotor};
use croqui::elevacao::{AlvoDaFace, Face, face_no_toque};
use modelo::{Id, Movel, Nivel, PontoPlanta, Projeto};

use crate::MSG_MUDOU;
use crate::na_face::{Quadro, caixa_do_movel, caixas_das_chapas, quadro, refazer, vistos};

/// O que falta decidir ou fabricar no móvel, para o painel da parede.
pub struct SituacaoDoMovel {
    /// Alguma chapa do móvel tem material "a definir" (`Material::a_definir`).
    pub material_a_definir: bool,
    /// Frases do motor, sem repetir, na ordem dele, já com maiúscula e ponto final.
    pub pendencias: Vec<String>,
}

/// Começo da frase da ferragem de montagem que não tem item no padrão construtivo.
const FERRAGEM_SEM_ITEM: &str = "o padrão construtivo não indica";

/// O que falta decidir ou fabricar no móvel `movel`. Sem receita, sem o móvel ou com erro de geração,
/// as pendências saem vazias. Com material "a definir", as ferragens de montagem vazias ficam de fora
/// (o material é o que falta decidir antes delas).
pub fn situacao_do_movel(projeto: &Projeto, movel: Id<Movel>) -> SituacaoDoMovel {
    let material_a_definir = projeto.chapas_do_movel(movel).any(|(_, chapa)| {
        projeto
            .obter(chapa.material)
            .is_some_and(|material| material.a_definir())
    });
    let mut pendencias: Vec<String> = Vec::new();
    for pendencia in previsao_do_motor(projeto, movel) {
        if material_a_definir && ferragem_sem_item(&pendencia) {
            continue;
        }
        let frase = frase_da_pendencia(&pendencia.mensagem);
        if !frase.is_empty() && !pendencias.contains(&frase) {
            pendencias.push(frase);
        }
    }
    SituacaoDoMovel {
        material_a_definir,
        pendencias,
    }
}

/// As pendências que o motor daria para o móvel, sem gravar. Vazia se o motor não gera o móvel.
fn previsao_do_motor(projeto: &Projeto, movel: Id<Movel>) -> Vec<Pendencia> {
    let Some(mv) = projeto.obter(movel) else {
        return Vec::new();
    };
    match PrevisaoDoMotor.prever(projeto, movel, mv) {
        Some(previsao) if previsao.erro_geracao.is_none() => previsao.pendencias,
        _ => Vec::new(),
    }
}

/// Ferragem de montagem sem item no padrão construtivo: sem alvo e com a frase de `FERRAGEM_SEM_ITEM`.
fn ferragem_sem_item(pendencia: &Pendencia) -> bool {
    pendencia.codigo == CodigoPendencia::ItemAusente
        && pendencia.alvo.is_none()
        && pendencia
            .mensagem
            .trim_start()
            .starts_with(FERRAGEM_SEM_ITEM)
}

/// A frase da tela: sem espaço nas pontas, primeira letra maiúscula, ponto final se não tem.
fn frase_da_pendencia(mensagem: &str) -> String {
    let texto = mensagem.trim();
    let mut chars = texto.chars();
    let mut frase = match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    };
    if !frase.is_empty() && !frase.ends_with('.') {
        frase.push('.');
    }
    frase
}

/// Os nomes dos móveis que a pessoa espera ver nesta parede e não vê, na ordem de `Id`. Entra o móvel
/// encostado numa parede da face que não está em `vistos`. Para cada um: `d` é a distância com sinal do
/// centro à face; `de_costas_para_ca` diz se ele está de pé e de costas para a face (é do outro lado da
/// parede); `trecho` é a face que o toque no centro acha (`face_no_toque`).
/// - `trecho` desta face: entra, menos se `d < 0` e `de_costas_para_ca`.
/// - Outra face, com o centro do lado de dentro dela (`d'`, a mesma conta com o quadro dela): sai, porque
///   ela mostra ou acusa o móvel.
/// - Outra face, com `d' < 0`: entra se `d` não é negativo; senão sai.
/// - Sem `trecho`: sai se `d < 0` e `de_costas_para_ca`; senão, entra se o móvel está de pé e de costas
///   para a parede desta face (`de_costas_para_a_parede`), sem olhar o ambiente; senão, sai se o cômodo
///   desta face tem ambiente diferente do móvel.
///
/// O ambiente só vale sem `trecho`: o `modelo` obriga o móvel encostado a ter o ambiente da parede, que
/// pode não ser o do cômodo, e quando o trecho já diz de quem ele é, o ambiente só atrapalha. Sem
/// `trecho`, o móvel de costas para a parede desta face é o que o `criar_movel` faz numa face: ele é
/// desta face mesmo com o ambiente do cômodo diferente. `Err` se a parede mudou (ver `refazer`).
pub fn encostados_fora(projeto: &Projeto, face: &Face) -> Result<Vec<String>, String> {
    let face = refazer(projeto, face)?;
    let q = quadro(projeto, &face).ok_or_else(|| MSG_MUDOU.to_string())?;
    let na_vista: BTreeSet<Id<Movel>> = vistos(projeto, &face)?
        .into_iter()
        .map(|v| v.m.movel)
        .collect();
    let ambiente_do_comodo = face
        .comodo
        .and_then(|c| projeto.obter(c))
        .and_then(|c| c.ambiente);

    let mut moveis: Vec<(Id<Movel>, &Movel)> = projeto.moveis().iter().collect();
    moveis.sort_by_key(|(id, _)| *id);
    let mut nomes = Vec::new();
    for (id, movel) in moveis {
        let Some(parede) = movel.encostado_em else {
            continue;
        };
        if !face.paredes.iter().any(|p| p.parede == parede) || na_vista.contains(&id) {
            continue;
        }
        let centro = centro_em_planta(projeto, id, movel);
        let d = distancia(&q, centro);
        let de_costas = de_costas_para_ca(movel, &q);
        let entra = match face_no_toque(projeto, face.nivel, parede, centro) {
            Some(alvo) if alvo == face.alvo => !(d < 0.0 && de_costas),
            Some(alvo) => !do_lado_de_dentro(projeto, face.nivel, &alvo, centro) && d >= 0.0,
            None => {
                let outro_ambiente = ambiente_do_comodo.is_some_and(|a| movel.ambiente != a);
                !(d < 0.0 && de_costas) && (de_costas_para_a_parede(movel, &q) || !outro_ambiente)
            }
        };
        if entra {
            nomes.push(movel.nome.clone());
        }
    }
    Ok(nomes)
}

/// A distância com sinal do ponto `c` à face `q`: positiva do lado de dentro (`q.n`).
fn distancia(q: &Quadro, c: PontoPlanta) -> f64 {
    (c.x - q.e.x) * q.n[0] + (c.y - q.e.y) * q.n[1]
}

/// Se `c` está do lado de dentro da outra face `alvo` (`d'` não negativo). Sem a face (erro, ou sem
/// quadro), conta como do lado de dentro.
fn do_lado_de_dentro(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    c: PontoPlanta,
) -> bool {
    let Ok(outra) = croqui::elevacao::face(projeto, nivel, alvo) else {
        return true;
    };
    quadro(projeto, &outra).is_none_or(|q| distancia(&q, c) >= 0.0)
}

/// De pé, com a coluna Y do móvel apontando para dentro da face (`q.n`): o móvel está do outro lado da
/// parede, de costas para ela.
fn de_costas_para_ca(movel: &Movel, q: &Quadro) -> bool {
    let rot = &movel.posicao.rotacao;
    rot[2][2] > 1.0 - 1e-6 && rot[0][1] * q.n[0] + rot[1][1] * q.n[1] > 0.5
}

/// De pé, com a coluna Y do móvel apontando para fora da face (contra `q.n`): de costas para a parede
/// desta face, do lado de dentro. É como o `criar_movel` põe o móvel numa face.
fn de_costas_para_a_parede(movel: &Movel, q: &Quadro) -> bool {
    let rot = &movel.posicao.rotacao;
    rot[2][2] > 1.0 - 1e-6 && rot[0][1] * q.n[0] + rot[1][1] * q.n[1] < -0.5
}

/// O centro do móvel em planta, em mm no mundo (só x e y são usados): o meio da caixa no sistema do
/// móvel, levado pela posição dele (`translacao + rotacao · centro`). Sem caixa, a origem do móvel.
fn centro_em_planta(projeto: &Projeto, id: Id<Movel>, movel: &Movel) -> PontoPlanta {
    let centro = match caixa_do_movel(movel, &caixas_das_chapas(projeto, id)) {
        Some(c) => [
            (c[0][0] + c[0][1]) / 2.0,
            (c[1][0] + c[1][1]) / 2.0,
            (c[2][0] + c[2][1]) / 2.0,
        ],
        None => [0.0, 0.0, 0.0],
    };
    let m = movel.posicao.aplicar(centro);
    PontoPlanta::novo(m[0], m[1])
}
