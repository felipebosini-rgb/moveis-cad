//! Ida e volta: o projeto de exemplo exportado pelo `ifc` e convertido de volta pelo leitor deve
//! voltar com os mesmos objetos (Ids, nomes, medidas), com tolerância de 0,1 mm nas coordenadas.
//! Os campos que o formato não guarda (aqui: o sentido da abertura) são listados nos testes.

mod comum;

use comum::{aplicar_e_validar, exportar_exemplo, opcoes};
use leitor_ifc::{Conversao, OpcoesConversao, converter_bytes};
use modelo::{Id, PontoPlanta, Projeto};

const TOLERANCIA_MM: f64 = 0.1;

/// Opções de conversão de teste: os limites do produto, sem a trava de leituras simultâneas
/// (os testes deste binário rodam em paralelo).
pub fn opcoes_conversao() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

fn converter_exemplo(indice: usize) -> (Conversao, Projeto) {
    let (ifc, projeto, _perfil, _exportacao) = exportar_exemplo(indice);
    let conversao = converter_bytes(ifc, &opcoes(false), &opcoes_conversao())
        .expect("converter o IFC do exportador");
    (conversao, projeto)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCIA_MM
}

fn ponto_perto(a: &PontoPlanta, b: &PontoPlanta) -> bool {
    perto(a.x, b.x) && perto(a.y, b.y)
}

fn contorno_perto(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| ponto_perto(p, q))
}

/// O deslocamento aplicado pela conversão (zero quando o projeto está perto da origem).
fn somar(p: &PontoPlanta, (dx, dy): (f64, f64)) -> PontoPlanta {
    PontoPlanta::novo(p.x + dx, p.y + dy)
}

#[test]
fn perfis_de_fabrica_voltam_com_as_contagens_do_exemplo() {
    for indice in [0, 1] {
        let (c, _projeto) = converter_exemplo(indice);
        // Os dois níveis do projeto, mais o pavimento que o exportador cria para os objetos sem
        // nível ("Sem nível (elevação 0)"): a conversão lê o que o arquivo traz.
        assert_eq!(c.niveis.len(), 3, "perfil {indice}: níveis");
        assert_eq!(
            c.niveis
                .iter()
                .filter(|(_, n)| n.nome.starts_with("Sem nível"))
                .count(),
            1,
            "perfil {indice}: o pavimento extra do exportador"
        );
        assert_eq!(c.paredes.len(), 9, "perfil {indice}: paredes");
        assert_eq!(c.aberturas.len(), 6, "perfil {indice}: aberturas");
        assert_eq!(c.comodos.len(), 3, "perfil {indice}: cômodos");
        assert_eq!(c.pisos.len(), 4, "perfil {indice}: pisos");
        assert_eq!(c.forros.len(), 3, "perfil {indice}: forros");
        // Só chapas e móveis vão para referência: cada um volta como objeto de malha.
        assert!(
            c.pendentes_de_referencia
                .iter()
                .all(|p| matches!(p.tipo_ifc.as_str(), "IFCPLATE" | "IFCFURNITURE")),
            "perfil {indice}: só chapas e móveis são de referência"
        );
        assert_eq!(
            c.referencias.len(),
            c.pendentes_de_referencia.len(),
            "perfil {indice}: cada referência tem o seu objeto de malha"
        );
    }
}

#[test]
fn ids_e_campos_de_cada_objeto_voltam_iguais() {
    for indice in [0, 1] {
        let (c, original) = converter_exemplo(indice);
        let d = (c.relatorio.deslocamento_mm.0, c.relatorio.deslocamento_mm.1);

        for (id, parede) in original.paredes().iter() {
            let (_, lida) = c
                .paredes
                .iter()
                .find(|(i, _)| *i == id)
                .unwrap_or_else(|| panic!("perfil {indice}: parede {id:?} não voltou"));
            assert!(
                ponto_perto(&lida.inicio, &somar(&parede.inicio, (-d.0, -d.1)))
                    && ponto_perto(&lida.fim, &somar(&parede.fim, (-d.0, -d.1))),
                "perfil {indice}: extremos da parede {id:?}: {:?}-{:?} vs {:?}-{:?}",
                lida.inicio,
                lida.fim,
                parede.inicio,
                parede.fim
            );
            assert!(perto(lida.espessura, parede.espessura), "espessura {id:?}");
            assert!(perto(lida.altura, parede.altura), "altura {id:?}");
            assert_eq!(lida.lado_referencia, parede.lado_referencia, "lado {id:?}");
            assert_eq!(lida.fase, parede.fase, "fase {id:?}");
        }

        for (id, abertura) in original.aberturas().iter() {
            // O vão sem folha ganha o GlobalId do vazio do exportador, que não guarda o Id do
            // vão: nesse caso a abertura é achada pela parede e pela posição (pendência do PR 3).
            let (_, lida) = if abertura.tipo == modelo::TipoAbertura::Vao {
                c.aberturas
                    .iter()
                    .find(|(_, a)| {
                        a.parede == abertura.parede
                            && a.tipo == abertura.tipo
                            && perto(a.posicao, abertura.posicao)
                    })
                    .unwrap_or_else(|| panic!("perfil {indice}: vão {id:?} não voltou"))
            } else {
                c.aberturas
                    .iter()
                    .find(|(i, _)| *i == id)
                    .unwrap_or_else(|| panic!("perfil {indice}: abertura {id:?} não voltou"))
            };
            assert_eq!(lida.parede, abertura.parede, "parede da abertura {id:?}");
            assert_eq!(lida.tipo, abertura.tipo, "tipo {id:?}");
            assert!(perto(lida.posicao, abertura.posicao), "posição {id:?}");
            assert!(perto(lida.largura, abertura.largura), "largura {id:?}");
            assert!(perto(lida.altura, abertura.altura), "altura {id:?}");
            assert!(perto(lida.peitoril, abertura.peitoril), "peitoril {id:?}");
            // Campo que não volta: o sentido não tem convenção confirmada (aviso IR006).
            assert_eq!(lida.sentido, None, "sentido não é lido");
        }

        for (id, comodo) in original.comodos().iter() {
            let (_, lido) = c
                .comodos
                .iter()
                .find(|(i, _)| *i == id)
                .unwrap_or_else(|| panic!("perfil {indice}: cômodo {id:?} não voltou"));
            assert_eq!(lido.nome, comodo.nome, "nome {id:?}");
            assert!(
                contorno_perto(
                    &lido.contorno,
                    &comodo
                        .contorno
                        .iter()
                        .map(|p| somar(p, (-d.0, -d.1)))
                        .collect::<Vec<_>>()
                ),
                "contorno {id:?}"
            );
        }

        for (id, piso) in original.pisos().iter() {
            let (_, lido) = c
                .pisos
                .iter()
                .find(|(i, _)| *i == id)
                .unwrap_or_else(|| panic!("perfil {indice}: piso {id:?} não voltou"));
            assert_eq!(lido.comodo, piso.comodo, "cômodo do piso {id:?}");
            assert_eq!(lido.acabamento, piso.acabamento, "acabamento {id:?}");
            assert!(perto(lido.espessura, piso.espessura), "espessura {id:?}");
        }

        for (id, forro) in original.forros().iter() {
            let (_, lido) = c
                .forros
                .iter()
                .find(|(i, _)| *i == id)
                .unwrap_or_else(|| panic!("perfil {indice}: forro {id:?} não voltou"));
            assert_eq!(lido.comodo, forro.comodo, "cômodo do forro {id:?}");
            assert_eq!(lido.acabamento, forro.acabamento, "acabamento {id:?}");
            assert!(perto(lido.altura, forro.altura), "altura do forro {id:?}");
            // Forro de espessura zero é exportado sem corpo (IF004): volta com espessura zero,
            // e a conversão avisa (IR008) em vez de inventar um corpo.
            assert!(perto(lido.espessura, forro.espessura), "espessura {id:?}");
        }

        for (id, nivel) in original.niveis().iter() {
            let (_, lido) = c
                .niveis
                .iter()
                .find(|(i, _)| *i == id)
                .unwrap_or_else(|| panic!("perfil {indice}: nível {id:?} não voltou"));
            assert_eq!(lido.nome, nivel.nome, "nome do nível {id:?}");
            assert!(perto(lido.elevacao, nivel.elevacao), "elevação {id:?}");
            assert!(
                perto(lido.pe_direito, nivel.pe_direito),
                "pé-direito {id:?}"
            );
        }
    }
}

#[test]
fn nenhum_id_do_exemplo_e_gerado_de_novo() {
    let (c, original) = converter_exemplo(0);
    let originais: std::collections::BTreeSet<_> = original
        .paredes()
        .ids()
        .map(|i: Id<modelo::Parede>| i.uuid())
        .collect();
    let voltaram: std::collections::BTreeSet<_> = c.paredes.iter().map(|(i, _)| i.uuid()).collect();
    assert_eq!(originais, voltaram, "os Ids das paredes vêm do GlobalId");
}

#[test]
fn campos_que_nao_voltam_estao_listados_no_relatorio() {
    let (c, _) = converter_exemplo(0);
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR006"),
        "o sentido das aberturas de porta e janela gera aviso IR006"
    );
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR008"),
        "o forro de espessura zero, sem corpo, gera aviso IR008"
    );
    assert!(c.pisos.iter().all(|(_, p)| p.material.is_none()));
    assert!(c.forros.iter().all(|(_, f)| f.material.is_none()));
}

#[test]
fn ida_e_volta_aplicada_passa_na_validacao() {
    let mut falhas = Vec::new();
    for indice in [0, 1] {
        let (ifc, _, _, _) = exportar_exemplo(indice);
        let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
        if let Err(e) = aplicar_e_validar(&format!("perfil {indice}"), &c) {
            falhas.push(e);
        }
    }
    assert!(falhas.is_empty(), "{falhas:#?}");
}

#[test]
fn ida_e_volta_campos_que_o_teste_do_pr_nao_compara() {
    let mut falhas = Vec::new();
    for indice in [0, 1] {
        let (ifc, original, _, _) = exportar_exemplo(indice);
        let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
        let nome_amb_conv = |id| {
            c.ambientes
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, a)| a.nome.clone())
        };
        for (id, p) in original.paredes().iter() {
            let Some((_, l)) = c.paredes.iter().find(|(i, _)| *i == id) else {
                continue;
            };
            let orig = original.obter(p.ambiente).map(|a| a.nome.clone());
            if nome_amb_conv(l.ambiente) != orig {
                falhas.push(format!(
                    "perfil {indice}: ambiente da parede {id:?}: {:?} vs {:?}",
                    nome_amb_conv(l.ambiente),
                    orig
                ));
            }
        }
        for (id, a) in original.aberturas().iter() {
            if let Some((_, l)) = c.aberturas.iter().find(|(i, _)| *i == id)
                && l.fase != a.fase
            {
                falhas.push(format!("perfil {indice}: fase da abertura {id:?}"));
            }
        }
        for (id, co) in original.comodos().iter() {
            let Some((_, l)) = c.comodos.iter().find(|(i, _)| *i == id) else {
                continue;
            };
            if l.nivel != co.nivel {
                falhas.push(format!("perfil {indice}: nível do cômodo {id:?}"));
            }
            let pe_o = original.pe_direito_efetivo(id);
            let pe_l = l.pe_direito.or_else(|| {
                c.niveis
                    .iter()
                    .find(|(i, _)| *i == l.nivel)
                    .map(|(_, n)| n.pe_direito)
            });
            if !matches!((pe_o, pe_l), (Some(a), Some(b)) if perto(a, b)) {
                falhas.push(format!(
                    "perfil {indice}: pé-direito efetivo do cômodo {id:?}: {pe_o:?} vs {pe_l:?}"
                ));
            }
        }
        for (id, p) in original.pisos().iter() {
            let Some((_, l)) = c.pisos.iter().find(|(i, _)| *i == id) else {
                continue;
            };
            if l.fase != p.fase {
                falhas.push(format!("perfil {indice}: fase do piso {id:?}"));
            }
            if p.contorno.is_some() != l.contorno.is_some() {
                falhas.push(format!(
                    "perfil {indice}: contorno do piso {id:?}: {:?} vs {:?}",
                    p.contorno, l.contorno
                ));
            }
        }
        for (id, f) in original.forros().iter() {
            let Some((_, l)) = c.forros.iter().find(|(i, _)| *i == id) else {
                continue;
            };
            if l.fase != f.fase {
                falhas.push(format!("perfil {indice}: fase do forro {id:?}"));
            }
            if f.contorno.is_some() != l.contorno.is_some() {
                falhas.push(format!("perfil {indice}: contorno do forro {id:?}"));
            }
        }
    }
    println!("{falhas:#?}");
    assert!(falhas.is_empty(), "{falhas:#?}");
}
