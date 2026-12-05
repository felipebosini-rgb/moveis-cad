//! Explodir (`X`, `EXPLODE`): desfaz o objeto composto nas partes (E15).
//!
//! # Regras
//!
//! - **Polilinha** (aberta ou fechada): uma **linha** por segmento reto e um **arco** por segmento
//!   em arco (os arcos horários são convertidos, pois o arco é sempre anti-horário). Soma dos
//!   comprimentos igual à da polilinha (E15). As larguras se perdem, como no AutoCAD.
//! - **Inserção de bloco**: as entidades do bloco, transformadas pela posição, rotação e escala
//!   da inserção, no lugar dela (um nível: bloco dentro de bloco continua inserção). A escala
//!   precisa ser **uniforme** e **sem espelho**; senão a inserção não se explode (aviso). O que
//!   está na camada `0` passa para a camada da inserção e a cor "por bloco" para a da inserção.
//!   Os atributos não são levados (aviso).
//! - **Cota**: vira as entidades do desenho dela (linhas, setas, texto) como entidades soltas;
//!   a cota sai. Cota sem desenho (desatualizada, sem bloco) não se explode. O bloco `*D` fica
//!   no documento (órfão), como o AutoCAD deixa até o `PURGE`.
//! - **Hachura**: **não portado** (a explosão em linhas depende do contorno e do padrão; sem um
//!   caminho limpo, ver decisão 13 do rastreio). Recusa com o motivo.
//! - Linha, arco, círculo, texto, ponto etc. não se explodem (aviso por tipo).
//! - Camada travada, desligada ou congelada: não se explode. As entidades novas têm `Id` novos
//!   e entram no lugar do original, na mesma ordem de desenho. Um passo de desfazer.

use modelo::{Documento2D, Entidade2D, Forma2D, Id};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::geo::{Caminho, Elevacao, Origem, finito, p};
use super::transformacao::{Similaridade, transformar_entidade};

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

fn nada(motivo: impl Into<String>) -> MotivoDeComando {
    MotivoDeComando::NadaParaExplodir {
        motivo: motivo.into(),
    }
}

/// Explode os `ids`.
pub fn explodir(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ctx: &Contexto<'_>,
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
    let mut motivos: Vec<String> = Vec::new();
    let mut primeiro: Option<MotivoDeComando> = None;
    let mut explodidos = 0usize;
    for (id, _) in &alvos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        match explodir_uma(documento, e) {
            Ok((novas, avisos)) => {
                plano.expandir(*id, novas);
                explodidos += 1;
                for a in avisos {
                    plano.avisar(a);
                }
            }
            Err(m) => {
                motivos.push(format!("{}: {m}", e.nome_dxf()));
                primeiro.get_or_insert(m);
            }
        }
    }
    drop(indice);
    if explodidos == 0 {
        let mut r = recusa(primeiro.unwrap_or_else(|| nada("nenhum objeto selecionado")));
        for m in motivos {
            r.avisar(m);
        }
        return r;
    }
    for m in motivos {
        plano.avisar(m);
    }
    let mut r = efetivar(documento, plano, ctx, false);
    if r.mudou {
        alvos.avisar(&mut r);
    }
    r
}

fn explodir_uma(
    documento: &Documento2D,
    e: &Entidade2D,
) -> Result<(Vec<Entidade2D>, Vec<String>), MotivoDeComando> {
    if !no_plano(e) {
        return Err(MotivoDeComando::ForaDoPlano);
    }
    match &e.forma {
        Forma2D::Polilinha(_) => {
            let (c, _) = Caminho::de_forma(&e.forma).ok_or(MotivoDeComando::GeometriaDegenerada)?;
            let z = Elevacao::da_forma(&e.forma);
            let mut novas = Vec::with_capacity(c.trechos.len());
            for t in &c.trechos {
                let t = if t.bojo < 0.0 { t.inverso() } else { *t };
                let unico = Caminho {
                    trechos: vec![t],
                    fechado: false,
                };
                let f = unico
                    .para_forma(Origem::Arco, None, &z)
                    .ok_or(MotivoDeComando::GeometriaDegenerada)?;
                novas.push(Entidade2D::com_propriedades(f, e.comuns.clone()));
            }
            if novas.is_empty() {
                return Err(nada("a polilinha não tem segmentos"));
            }
            Ok((novas, Vec::new()))
        }
        Forma2D::Insercao(ins) => {
            let bloco = documento
                .bloco(&ins.nome_bloco)
                .ok_or_else(|| nada(format!("o bloco {} não existe", ins.nome_bloco)))?;
            let (sx, sy) = (ins.escala.x, ins.escala.y);
            let tol = 1e-9 * sx.abs().max(sy.abs());
            if !(sx.is_finite() && sy.is_finite() && ins.rotacao.is_finite())
                || (sx.abs() - sy.abs()).abs() > tol
                || sx * sy <= 0.0
            {
                return Err(nada(
                    "a escala da inserção não é uniforme (ou espelha): explodir não é possível",
                ));
            }
            let base = p(bloco.ponto_base.x, bloco.ponto_base.y);
            let mut s = Similaridade {
                reflete: false,
                escala: sx.abs(),
                angulo: ins.rotacao.to_radians()
                    + if sx < 0.0 { std::f64::consts::PI } else { 0.0 },
                tx: 0.0,
                ty: 0.0,
                texto_legivel: true,
            };
            let q = s.ponto(base);
            s.tx = ins.posicao.x - q.x;
            s.ty = ins.posicao.y - q.y;
            if !s.valida() || !finito(base) {
                return Err(MotivoDeComando::GeometriaDegenerada);
            }
            let mut novas = Vec::with_capacity(bloco.entidades.len());
            let mut puladas = 0usize;
            for be in &bloco.entidades {
                let Some(mut n) = transformar_entidade(be, &s) else {
                    puladas += 1;
                    continue;
                };
                n.id = Id::novo();
                if n.comuns.camada == "0" {
                    n.comuns.camada = e.comuns.camada.clone();
                }
                if n.comuns.cor == 0 {
                    n.comuns.cor = e.comuns.cor;
                    n.comuns.cor_rgb = e.comuns.cor_rgb;
                }
                novas.push(n);
            }
            let mut avisos = Vec::new();
            if puladas > 0 {
                avisos.push(format!(
                    "{puladas} entidade(s) do bloco {} não puderam ser transformadas e ficaram de fora.",
                    ins.nome_bloco
                ));
            }
            if !ins.atributos.is_empty() {
                avisos.push("Os atributos da inserção não foram levados.".to_owned());
            }
            if novas.is_empty() {
                return Err(nada("o bloco não tem entidades que se levem"));
            }
            Ok((novas, avisos))
        }
        Forma2D::Cota(c) => {
            if c.nome_bloco.is_empty() {
                return Err(nada("a cota está sem desenho (desatualizada)"));
            }
            let bloco = documento
                .bloco(&c.nome_bloco)
                .ok_or_else(|| nada("o desenho da cota não existe"))?;
            let novas: Vec<Entidade2D> = bloco
                .entidades
                .iter()
                .map(|be| {
                    let mut n = be.clone();
                    n.id = Id::novo();
                    if n.comuns.camada == "0" {
                        n.comuns.camada = e.comuns.camada.clone();
                    }
                    // Cor PorBloco (0) herda a da cota, como nas partes de uma inserção.
                    if n.comuns.cor == 0 {
                        n.comuns.cor = e.comuns.cor;
                        n.comuns.cor_rgb = e.comuns.cor_rgb;
                    }
                    n
                })
                .collect();
            if novas.is_empty() {
                return Err(nada("o desenho da cota está vazio"));
            }
            Ok((novas, Vec::new()))
        }
        Forma2D::Hachura(_) => Err(nada(
            "a hachura não é explodida nesta versão (sem caminho limpo do padrão para linhas)",
        )),
        Forma2D::Linha(_)
        | Forma2D::Arco(_)
        | Forma2D::Circulo(_)
        | Forma2D::Texto(_)
        | Forma2D::TextoMultilinha(_)
        | Forma2D::Ponto(_) => Err(nada("este tipo de objeto não se explode")),
        _ => Err(nada("tipo de objeto não suportado")),
    }
}
