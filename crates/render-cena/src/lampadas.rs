//! Luzes artificiais da foto final: as [`Luz`] do Realista viram [`LuzCena`], no espaço glTF.
//!
//! Só entram as luzes que [`Luz::e_valida`]; as outras contam num aviso. Uma fita cuja emissão é
//! paralela a ela não emite para lugar nenhum: fica de fora, com aviso. Acima de
//! [`LIMITE_DE_LUZES`], ficam as de maior intensidade em candelas.

use vista3d::V3;
use vista3d::matematica::{comprimento, dot, normalizar, subtrair};
use vista3d::realista::{Luz, TipoLuz};

use crate::cena::{LuzCena, para_gltf, para_gltf_direcao};

/// Quantas luzes a foto aceita (o leitor do adaptador confere o mesmo limite).
pub const LIMITE_DE_LUZES: usize = 1024;

/// Abaixo disso, a parte perpendicular da emissão da fita (com a emissão unitária) é zero: a
/// fita emite só de lado, e fica de fora.
const PERPENDICULAR_MINIMA: f64 = 1e-3;

/// As luzes da foto e os avisos do que ficou de fora.
#[derive(Clone, Debug, PartialEq)]
pub struct LuzesDaFoto {
    pub luzes: Vec<LuzCena>,
    pub avisos: Vec<String>,
}

/// Converte as luzes do Realista (mm, Z para cima) para a cena da foto, com a `origem` subtraída
/// antes da conversão para metros glTF.
pub fn luzes_da_foto(luzes: &[Luz], origem: V3) -> LuzesDaFoto {
    let mut avisos = Vec::new();
    let invalidas = luzes.iter().filter(|l| !l.e_valida()).count();
    if invalidas > 0 {
        avisos.push(format!("{invalidas} luz(es) inválida(s) ficaram de fora"));
    }
    let mut convertidas: Vec<(f64, LuzCena)> = Vec::new();
    let mut paralelas = 0usize;
    for l in luzes.iter().filter(|l| l.e_valida()) {
        match converter(l, origem) {
            Some(c) => convertidas.push((l.intensidade_cd(), c)),
            None => paralelas += 1,
        }
    }
    if paralelas > 0 {
        avisos.push(format!(
            "{paralelas} fita(s) com emissão paralela à fita ficaram de fora"
        ));
    }
    if convertidas.len() > LIMITE_DE_LUZES {
        convertidas.sort_by(|a, b| b.0.total_cmp(&a.0));
        let sobra = convertidas.len() - LIMITE_DE_LUZES;
        convertidas.truncate(LIMITE_DE_LUZES);
        avisos.push(format!(
            "{sobra} luz(es) além de {LIMITE_DE_LUZES} ficaram de fora (as de menor intensidade)"
        ));
    }
    LuzesDaFoto {
        luzes: convertidas.into_iter().map(|(_, c)| c).collect(),
        avisos,
    }
}

/// Uma luz válida no espaço glTF; `None` para a fita de emissão paralela.
fn converter(l: &Luz, origem: V3) -> Option<LuzCena> {
    let no_glb = |p: V3| para_gltf(subtrair(p, origem));
    let cor = l.cor().map(|c| c as f32);
    let lumens = l.lumens() as f32;
    match l.tipo {
        TipoLuz::Pontual => Some(LuzCena::Pontual {
            posicao: no_glb(l.posicao),
            lumens,
            cor,
        }),
        TipoLuz::Spot { direcao, .. } => {
            let (cos_interno, cos_corte) = l.cossenos_do_cone();
            Some(LuzCena::Spot {
                posicao: no_glb(l.posicao),
                direcao: para_gltf_direcao(normalizar(direcao)),
                candelas: l.intensidade_cd() as f32,
                cos_interno: cos_interno as f32,
                cos_corte: cos_corte as f32,
                cor,
            })
        }
        TipoLuz::Fita {
            fim,
            direcao_emissao,
        } => {
            let eixo = normalizar(subtrair(fim, l.posicao));
            let emissao = normalizar(direcao_emissao);
            let no_eixo = dot(emissao, eixo);
            let perpendicular = [
                emissao[0] - no_eixo * eixo[0],
                emissao[1] - no_eixo * eixo[1],
                emissao[2] - no_eixo * eixo[2],
            ];
            if comprimento(perpendicular) < PERPENDICULAR_MINIMA {
                return None;
            }
            Some(LuzCena::Fita {
                inicio: no_glb(l.posicao),
                fim: no_glb(fim),
                emissao: para_gltf_direcao(normalizar(perpendicular)),
                lumens,
                cor,
            })
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn a_pontual_sai_em_metros_com_a_origem_subtraida() {
        let l = Luz::pontual([3000.0, 1000.0, 2000.0], 1000.0, 4000.0);
        let r = luzes_da_foto(std::slice::from_ref(&l), [1000.0, 0.0, 0.0]);
        assert!(r.avisos.is_empty());
        let [
            LuzCena::Pontual {
                posicao,
                lumens,
                cor,
            },
        ] = r.luzes.as_slice()
        else {
            panic!("uma pontual: {:?}", r.luzes);
        };
        // (2000, 1000, 2000) mm -> glTF (2, 2, -1) m.
        assert_eq!(*posicao, [2.0, 2.0, -1.0]);
        assert!(perto(*lumens, 1000.0));
        let c = l.cor();
        assert!(perto(cor[1], c[1] as f32));
    }

    #[test]
    fn o_spot_leva_candelas_e_cossenos_do_cone() {
        // Para baixo (−Z do programa) é −Y no glTF.
        let l = Luz::spot(
            [0.0, 0.0, 2000.0],
            [0.0, 0.0, -1.0],
            60.0,
            0.4,
            1000.0,
            4000.0,
        );
        let r = luzes_da_foto(std::slice::from_ref(&l), [0.0; 3]);
        let [
            LuzCena::Spot {
                direcao,
                candelas,
                cos_interno,
                cos_corte,
                ..
            },
        ] = r.luzes.as_slice()
        else {
            panic!("um spot: {:?}", r.luzes);
        };
        assert_eq!(*direcao, [0.0, -1.0, 0.0]);
        assert!(perto(*candelas, l.intensidade_cd() as f32));
        let (interno, corte) = l.cossenos_do_cone();
        assert!(perto(*cos_interno, interno as f32));
        assert!(perto(*cos_corte, corte as f32));
        assert!(cos_interno > cos_corte);
    }

    #[test]
    fn a_fita_so_guarda_a_parte_perpendicular_da_emissao() {
        // Fita ao longo de X, emissão para baixo e um pouco para +X: só a parte para baixo fica.
        let l = Luz::fita(
            [0.0, 0.0, 2000.0],
            [1000.0, 0.0, 2000.0],
            [1.0, 0.0, -1.0],
            1000.0,
            4000.0,
        );
        let r = luzes_da_foto(&[l], [0.0; 3]);
        let [LuzCena::Fita { emissao, fim, .. }] = r.luzes.as_slice() else {
            panic!("uma fita: {:?}", r.luzes);
        };
        assert!(perto(emissao[1], -1.0));
        assert!(perto(emissao[0], 0.0));
        assert_eq!(*fim, [1.0, 2.0, 0.0]);
        assert!(r.avisos.is_empty());
    }

    #[test]
    fn a_fita_com_emissao_paralela_fica_de_fora_com_aviso() {
        let l = Luz::fita(
            [0.0; 3],
            [1000.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            1000.0,
            4000.0,
        );
        let r = luzes_da_foto(&[l], [0.0; 3]);
        assert!(r.luzes.is_empty());
        assert_eq!(
            r.avisos,
            vec!["1 fita(s) com emissão paralela à fita ficaram de fora".to_string()]
        );
    }

    #[test]
    fn a_luz_invalida_fica_de_fora_e_o_aviso_conta() {
        let ruim = Luz::pontual([0.0; 3], 0.0, 4000.0);
        let boa = Luz::pontual([0.0; 3], 500.0, 4000.0);
        let r = luzes_da_foto(&[ruim.clone(), boa, ruim], [0.0; 3]);
        assert_eq!(r.luzes.len(), 1);
        assert_eq!(
            r.avisos,
            vec!["2 luz(es) inválida(s) ficaram de fora".to_string()]
        );
    }

    #[test]
    fn acima_do_limite_ficam_as_de_maior_intensidade() {
        let luzes: Vec<Luz> = (1..=LIMITE_DE_LUZES + 1)
            .map(|i| Luz::pontual([0.0; 3], i as f64, 4000.0))
            .collect();
        let r = luzes_da_foto(&luzes, [0.0; 3]);
        assert_eq!(r.luzes.len(), LIMITE_DE_LUZES);
        let menor = r
            .luzes
            .iter()
            .filter_map(|l| match l {
                LuzCena::Pontual { lumens, .. } => Some(*lumens),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min);
        // A de 1 lúmen (a menor) saiu; a de 2 lúmens entrou.
        assert_eq!(menor, 2.0);
        assert_eq!(
            r.avisos,
            vec![format!(
                "1 luz(es) além de {LIMITE_DE_LUZES} ficaram de fora (as de menor intensidade)"
            )]
        );
    }

    #[test]
    fn o_json_usa_o_nome_do_tipo_de_cada_luz() {
        let luzes = [
            Luz::pontual([0.0; 3], 100.0, 4000.0),
            Luz::spot(
                [0.0, 0.0, 2000.0],
                [0.0, 0.0, -1.0],
                60.0,
                0.4,
                100.0,
                4000.0,
            ),
            Luz::fita(
                [0.0; 3],
                [1000.0, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                100.0,
                4000.0,
            ),
        ];
        let json = serde_json::to_string(&luzes_da_foto(&luzes, [0.0; 3]).luzes).unwrap();
        for tipo in [
            "\"tipo\":\"pontual\"",
            "\"tipo\":\"spot\"",
            "\"tipo\":\"fita\"",
        ] {
            assert!(json.contains(tipo), "falta {tipo} em {json}");
        }
    }
}
