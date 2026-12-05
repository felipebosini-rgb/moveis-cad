//! Igualar propriedades (`MA`, `MATCHPROP`) e mudar camada, cor e tipo de linha das entidades
//! selecionadas.
//!
//! - **Mudar camada**: a camada de destino precisa existir e não estar congelada; desligada ou
//!   travada recebe com aviso (o objeto some ou fica intocável, como a criação em camada atual).
//! - **Cor**: por camada, por bloco, índice ACI (1 a 255) ou RGB (`0xRRGGBB`).
//! - **Tipo de linha**: por camada (vazio), por bloco, ou um nome que exista no documento.
//! - **Igualar**: copia da entidade de origem para os destinos as propriedades pedidas
//!   ([`QuaisPropriedades`]): camada, cor, tipo de linha, escala do tipo de linha e espessura. A
//!   origem pode estar em camada travada (só se lê); a geometria dos destinos não muda.
//! - Camada travada, desligada ou congelada nos destinos: não se altera (avisos).
//! - Nenhum comando mexe na geometria, então as cotas ligadas não precisam seguir. Um passo.

use modelo::{Documento2D, Entidade2D, Id};

use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::motivo::invalido;

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// A cor de uma entidade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorDeEntidade {
    PorCamada,
    PorBloco,
    /// Índice ACI de 1 a 255.
    Aci(i32),
    /// `0xRRGGBB`.
    Rgb(u32),
}

/// Quais propriedades o igualar copia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuaisPropriedades {
    pub camada: bool,
    pub cor: bool,
    pub tipo_linha: bool,
    pub escala_tipo_linha: bool,
    pub espessura: bool,
}

impl Default for QuaisPropriedades {
    fn default() -> Self {
        QuaisPropriedades {
            camada: true,
            cor: true,
            tipo_linha: true,
            escala_tipo_linha: true,
            espessura: true,
        }
    }
}

fn alterar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ctx: &Contexto<'_>,
    avisos_extra: Vec<String>,
    mudar: impl Fn(&mut Entidade2D) -> bool,
) -> ResultadoEdicao {
    if ids.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, ids, true);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let mut plano = Plano::default();
    for (id, _) in &alvos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        let mut n = e.clone();
        if mudar(&mut n) {
            plano.trocar_sem_seguir(*id, n);
        }
    }
    drop(indice);
    if plano.vazio() {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    for a in avisos_extra {
        plano.avisar(a);
    }
    let mut r = efetivar(documento, plano, ctx, false);
    if r.mudou {
        alvos.avisar(&mut r);
    }
    r
}

/// Põe as entidades na camada `nome`.
pub fn mudar_camada(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    nome: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let mut avisos = Vec::new();
    // O nome como o resto do documento o guarda: sem espaços nas pontas e com a caixa da camada
    // que existe (`pecas` e `PECAS` são a mesma camada; a entidade grava `PECAS`).
    let nome = nome.trim();
    let nome = documento
        .camada(nome)
        .map_or_else(|| nome.to_owned(), |c| c.nome.clone());
    let nome = nome.as_str();
    match documento.camada(nome) {
        None if nome == "0" => {}
        None => {
            return recusa(invalido(format!("A camada {nome} não existe.")));
        }
        Some(c) if c.congelada => {
            return recusa(MotivoDeComando::CamadaAtualNaoServe {
                nome: nome.to_owned(),
            });
        }
        Some(c) if !c.ligada => avisos.push(format!(
            "A camada {nome} está desligada: os objetos não aparecem até ligá-la."
        )),
        Some(c) if c.travada => avisos.push(format!(
            "A camada {nome} está travada: os objetos não se alteram até destravá-la."
        )),
        Some(_) => {}
    }
    let nome = nome.to_owned();
    alterar(documento, ids, ctx, avisos, move |e| {
        if e.comuns.camada == nome {
            false
        } else {
            e.comuns.camada = nome.clone();
            true
        }
    })
}

/// Muda a cor das entidades.
pub fn mudar_cor(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    cor: CorDeEntidade,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let (aci, rgb) = match cor {
        CorDeEntidade::PorCamada => (modelo::COR_POR_CAMADA, None),
        CorDeEntidade::PorBloco => (modelo::COR_POR_BLOCO, None),
        CorDeEntidade::Aci(n) if (1..=255).contains(&n) => (n, None),
        CorDeEntidade::Aci(n) => {
            return recusa(invalido(format!(
                "O índice de cor {n} não existe (1 a 255)."
            )));
        }
        CorDeEntidade::Rgb(v) if v <= 0xFF_FFFF => (modelo::COR_POR_CAMADA, Some(v)),
        CorDeEntidade::Rgb(_) => return recusa(invalido("A cor RGB passa de 0xFFFFFF.")),
    };
    alterar(documento, ids, ctx, Vec::new(), move |e| {
        if e.comuns.cor == aci && e.comuns.cor_rgb == rgb {
            false
        } else {
            e.comuns.cor = aci;
            e.comuns.cor_rgb = rgb;
            true
        }
    })
}

/// Muda o tipo de linha: `""` ou `PorCamada` volta ao da camada; `PorBloco`; ou um nome do
/// documento.
pub fn mudar_tipo_de_linha(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    nome: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let alvo = match nome.trim() {
        "" => String::new(),
        n if n.eq_ignore_ascii_case("porcamada") || n.eq_ignore_ascii_case("bylayer") => {
            String::new()
        }
        n if n.eq_ignore_ascii_case("porbloco") || n.eq_ignore_ascii_case("byblock") => {
            "ByBlock".to_owned()
        }
        n => match documento.tipo_linha(n) {
            Some(t) => t.nome.clone(),
            None => {
                return recusa(MotivoDeComando::TipoLinhaInexistente { nome: n.to_owned() });
            }
        },
    };
    alterar(documento, ids, ctx, Vec::new(), move |e| {
        if e.comuns.tipo_linha == alvo {
            false
        } else {
            e.comuns.tipo_linha = alvo.clone();
            true
        }
    })
}

/// Copia as propriedades de `origem` para os `destinos`.
pub fn igualar_propriedades(
    documento: &mut Documento2D,
    origem: Id<Entidade2D>,
    destinos: &[Id<Entidade2D>],
    quais: QuaisPropriedades,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let o = resolver_alvos(documento, &indice, &regras, &[origem], false);
    let Some(e) = o
        .ids
        .first()
        .and_then(|(id, _)| indice.entidade(documento, *id))
    else {
        return ResultadoEdicao::recusado(o.recusa());
    };
    let modelo_props = e.comuns.clone();
    drop(indice);
    let destinos: Vec<Id<Entidade2D>> = destinos.iter().copied().filter(|d| *d != origem).collect();
    alterar(documento, &destinos, ctx, Vec::new(), move |d| {
        let antes = d.comuns.clone();
        if quais.camada {
            d.comuns.camada = modelo_props.camada.clone();
        }
        if quais.cor {
            d.comuns.cor = modelo_props.cor;
            d.comuns.cor_rgb = modelo_props.cor_rgb;
        }
        if quais.tipo_linha {
            d.comuns.tipo_linha = modelo_props.tipo_linha.clone();
        }
        if quais.escala_tipo_linha {
            d.comuns.escala_tipo = modelo_props.escala_tipo;
        }
        if quais.espessura {
            d.comuns.espessura = modelo_props.espessura;
        }
        d.comuns != antes
    })
}
