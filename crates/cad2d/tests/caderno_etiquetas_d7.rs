//! Etiquetas do caderno (D7, PR 9a item 5): cômodo (nome, área com 2 casas, nível e piso),
//! abertura (código do quantitativos) e ponto (altura ou A DEFINIR), com altura mínima de 2,5 mm
//! de papel, sem colidir com outra etiqueta nem com cota, e "A DEFINIR" em vermelho.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar, verificar_sobreposicao_etiquetas};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::{
    CodigoDeAviso, Escopo, EtiquetasDeComodo, LimitesDaVista, ParametrosVista, gerar_planta,
};
use modelo::{Documento2D, Forma2D, Projeto, TipoDaVista};

const COR_VERMELHA: i32 = 1;

/// Os documentos das plantas dos níveis do caderno da casa (térreo e superior) com o denominador da
/// escala de cada uma, depois de aplicado.
fn plantas_da_casa(projeto: &mut Projeto) -> Vec<(u32, Documento2D)> {
    let plano = gerar(projeto, &OpcoesDoCaderno::default());
    let res = aplicar(projeto, &plano).expect("aplicar");
    res.vistas_criadas
        .iter()
        .filter_map(|id| {
            let d = projeto.obter(*id)?;
            // Só as plantas dos níveis: a planta de piso (R1) tem outras etiquetas.
            if !matches!(
                d.tipo,
                TipoDaVista::Planta { .. } | TipoDaVista::PlantaDoCaderno { .. }
            ) || !d.nome.starts_with("Planta - ")
            {
                return None;
            }
            let den = d.escala.denominador();
            let doc = gerar_documentos_da_vista(projeto, *id, LimitesDaVista::default()).gerada;
            Some((den, doc))
        })
        .collect()
}

/// Os textos (valor, altura, cor) de um documento.
fn textos(doc: &Documento2D) -> Vec<(String, f64, i32)> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.valor.clone(), t.altura, e.comuns.cor)),
            _ => None,
        })
        .collect()
}

fn texto_do_nivel(elevacao_mm: f64) -> String {
    let m = elevacao_mm / 1000.0;
    if m.abs() < 0.0005 {
        "±0,00".to_owned()
    } else {
        format!("{m:+.2}").replace('.', ",")
    }
}

#[test]
fn etiquetas_da_planta_tem_no_minimo_2_5_mm_de_papel() {
    let mut casa = casa_d7::montar_casa_d7();
    let plantas = plantas_da_casa(&mut casa.projeto);
    assert_eq!(plantas.len(), 2, "uma planta por nível");
    for (den, doc) in &plantas {
        let minimo = 2.5 * f64::from(*den);
        for (valor, altura, _) in textos(doc) {
            assert!(
                altura >= minimo - 1e-9,
                "etiqueta {valor:?} com {altura} mm de modelo: menos de 2,5 mm de papel a 1:{den}"
            );
        }
    }
}

/// Textos que a planta do nível não conseguiu pôr sem lugar (aviso `EtiquetaSemLugar`, S5 da 2ª
/// revisão do PR 142). Só eles podem ficar sobre uma cota, e o aviso diz isso.
fn sem_lugar_do_nivel(
    projeto: &Projeto,
    nivel: modelo::Id<modelo::Nivel>,
    den: u32,
) -> Vec<String> {
    gerar_planta(
        projeto,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            escala: f64::from(den),
            etiquetas: EtiquetasDeComodo::Caderno,
            ..ParametrosVista::default()
        },
    )
    .avisos
    .iter()
    .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
    .filter_map(|a| a.mensagem.split('"').nth(1).map(str::to_owned))
    .collect()
}

#[test]
fn etiquetas_nao_colidem_entre_si_nem_com_cotas() {
    let mut casa = casa_d7::montar_casa_d7();
    let plantas = plantas_da_casa(&mut casa.projeto);
    for (den, doc) in &plantas {
        let sem_lugar: Vec<String> = [casa.nivel_terreo, casa.nivel_superior]
            .into_iter()
            .flat_map(|n| sem_lugar_do_nivel(&casa.projeto, n, *den))
            .collect();
        let colisoes: Vec<(usize, usize)> = verificar_sobreposicao_etiquetas(doc, f64::from(*den))
            .into_iter()
            .filter(|(i, j)| {
                let sem = |k: usize| match &doc.modelo[k].forma {
                    Forma2D::Texto(t) => sem_lugar.contains(&t.valor),
                    _ => false,
                };
                !(sem(*i) || sem(*j))
            })
            .collect();
        let descreve = |i: usize| match &doc.modelo[i].forma {
            Forma2D::Texto(t) => format!("texto {:?}", t.valor),
            Forma2D::Cota(_) => "cota".to_owned(),
            _ => "outra".to_owned(),
        };
        let pares: Vec<String> = colisoes
            .iter()
            .map(|(i, j)| format!("{} x {}", descreve(*i), descreve(*j)))
            .collect();
        assert!(
            colisoes.is_empty(),
            "etiquetas com lugar se sobrepõem (só as sem lugar, com aviso, podem): {pares:?}"
        );
    }
}

#[test]
fn cada_comodo_leva_nome_area_nivel_e_piso() {
    let mut casa = casa_d7::montar_casa_d7();
    let plantas = plantas_da_casa(&mut casa.projeto);
    let todos: Vec<String> = plantas
        .iter()
        .flat_map(|(_, d)| textos(d).into_iter().map(|t| t.0))
        .collect();

    let mut conferidos = 0;
    for (cid, comodo) in casa.projeto.comodos().iter() {
        let nivel = casa.projeto.obter(comodo.nivel).expect("nível do cômodo");
        let area = format!("{:.2}", comodo.area_m2()).replace('.', ",");
        let piso = casa
            .projeto
            .pisos()
            .iter()
            .find(|(_, p)| p.comodo == cid)
            .map(|(_, p)| p.acabamento.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "A DEFINIR".to_owned());
        let esperado = format!(
            "{area} m² | N.A. {} | {piso}",
            texto_do_nivel(nivel.elevacao)
        );
        // S5: sem lugar a linha cheia (1:50 em cômodo pequeno), sai a linha principal: só a área.
        let reduzido = format!("{area} m²");
        assert!(
            todos.contains(&esperado) || todos.contains(&reduzido),
            "cômodo {} sem a etiqueta {esperado:?} (nem a reduzida {reduzido:?})",
            comodo.nome
        );
        assert!(
            todos.contains(&comodo.nome),
            "cômodo {} sem o nome na planta",
            comodo.nome
        );
        conferidos += 1;
    }
    assert_eq!(conferidos, 6, "os 6 cômodos da casa");
}

#[test]
fn cada_abertura_leva_seu_codigo_do_quantitativos() {
    let mut casa = casa_d7::montar_casa_d7();
    let perfil = quantitativos::perfis_de_fabrica()
        .into_iter()
        .next()
        .expect("perfil de fábrica");
    let codigos = quantitativos::codigos_das_aberturas(&casa.projeto, &perfil);
    assert_eq!(codigos.len(), 8, "os 8 vãos da casa têm código");

    let plantas = plantas_da_casa(&mut casa.projeto);
    let mut achados = 0;
    for (_, doc) in &plantas {
        for (valor, _, _) in textos(doc) {
            if codigos.values().any(|c| *c == valor) {
                achados += 1;
            }
        }
    }
    assert_eq!(
        achados, 8,
        "cada abertura aparece uma vez na planta do nível dela"
    );
}

#[test]
fn a_definir_sai_em_vermelho_nas_etiquetas() {
    let mut casa = casa_d7::montar_casa_d7();
    let plantas = plantas_da_casa(&mut casa.projeto);
    let mut vistos = 0;
    for (_, doc) in &plantas {
        for (valor, _, cor) in textos(doc) {
            if valor.contains("A DEFINIR") {
                vistos += 1;
                assert_eq!(cor, COR_VERMELHA, "{valor:?} deve sair em vermelho");
            }
        }
    }
    assert!(
        vistos >= 1,
        "a casa tem pelo menos um A DEFINIR (piso sem descrição)"
    );
}
