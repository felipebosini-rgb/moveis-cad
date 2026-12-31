//! Luzes artificiais da foto final: as [`Luz`] do Realista viram [`LuzCena`], no espaço glTF.
//!
//! Só entram as luzes que [`Luz::e_valida`]; as outras contam num aviso. Uma fita cuja emissão é
//! paralela a ela não emite para lugar nenhum: fica de fora, com aviso. Acima de
//! [`LIMITE_DE_LUZES`], ficam as de maior intensidade em candelas.

use vista3d::V3;
use vista3d::matematica::{normalizar, subtrair};
use vista3d::realista::{Luz, TipoLuz};

use crate::cena::{LuzCena, para_gltf, para_gltf_direcao};

/// Quantas luzes a foto aceita (o leitor do adaptador confere o mesmo limite).
pub const LIMITE_DE_LUZES: usize = 1024;

/// Comprimento mínimo da fita, em metros glTF (0,2 mm), depois da conversão para f32.
const FITA_MINIMA_M: f32 = 0.0002;

/// Teto de lumens e candelas que o leitor aceita (1e9).
const LUMENS_MAXIMO: f32 = 1.0e9;

/// Teto de cada componente da cor da luz que o leitor aceita.
const COR_MAXIMA: f32 = 100.0;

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
    let mut fora_da_faixa = 0usize;
    for l in luzes.iter().filter(|l| l.e_valida()) {
        match converter(l, origem) {
            Conversao::Entra(c) => convertidas.push((l.intensidade_cd(), c)),
            Conversao::Paralela => paralelas += 1,
            Conversao::ForaDaFaixa => fora_da_faixa += 1,
        }
    }
    if paralelas > 0 {
        avisos.push(format!(
            "{paralelas} fita(s) com emissão paralela à fita ficaram de fora"
        ));
    }
    if fora_da_faixa > 0 {
        avisos.push(format!(
            "{fora_da_faixa} luz(es) com valor fora da faixa ficaram de fora"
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

/// O resultado de converter uma luz válida do Realista.
enum Conversao {
    Entra(LuzCena),
    /// Fita cuja emissão é paralela a ela: não emite para lugar nenhum.
    Paralela,
    /// Valor que o leitor do adaptador recusaria, depois da conversão para f32.
    ForaDaFaixa,
}

/// Dentro de `minimo` e `maximo`, e finito (f32).
fn dentro(x: f32, minimo: f32, maximo: f32) -> bool {
    x.is_finite() && x >= minimo && x <= maximo
}

/// Uma luz válida no espaço glTF (os mesmos limites que o leitor do adaptador confere).
fn converter(l: &Luz, origem: V3) -> Conversao {
    let no_glb = |p: V3| para_gltf(subtrair(p, origem));
    let cor = l.cor().map(|c| c as f32);
    if !cor.iter().all(|c| dentro(*c, 0.0, COR_MAXIMA)) {
        return Conversao::ForaDaFaixa;
    }
    let lumens = l.lumens() as f32;
    let candelas = l.intensidade_cd() as f32;
    match l.tipo {
        TipoLuz::Pontual => {
            let posicao = no_glb(l.posicao);
            if !dentro(lumens, 0.0, LUMENS_MAXIMO) || !posicao.iter().all(|v| v.is_finite()) {
                return Conversao::ForaDaFaixa;
            }
            Conversao::Entra(LuzCena::Pontual {
                posicao,
                lumens,
                cor,
            })
        }
        TipoLuz::Spot { direcao, .. } => {
            let (cos_interno, cos_corte) = l.cossenos_do_cone();
            let (cos_interno, cos_corte) = (cos_interno as f32, cos_corte as f32);
            let posicao = no_glb(l.posicao);
            if !posicao.iter().all(|v| v.is_finite())
                || !dentro(candelas, 0.0, LUMENS_MAXIMO)
                || !dentro(cos_interno, -1.0, 1.0)
                || !dentro(cos_corte, -1.0, 1.0)
                || cos_corte >= cos_interno
            {
                return Conversao::ForaDaFaixa;
            }
            Conversao::Entra(LuzCena::Spot {
                posicao,
                direcao: para_gltf_direcao(normalizar(direcao)),
                candelas,
                cos_interno,
                cos_corte,
                cor,
            })
        }
        TipoLuz::Fita {
            fim,
            direcao_emissao,
        } => {
            if !dentro(lumens, 0.0, LUMENS_MAXIMO) {
                return Conversao::ForaDaFaixa;
            }
            // Pontas já em f32: o comprimento e a emissão perpendicular saem do que o leitor vê.
            let inicio = no_glb(l.posicao);
            let fim = no_glb(fim);
            if !inicio.iter().chain(fim.iter()).all(|v| v.is_finite()) {
                return Conversao::ForaDaFaixa;
            }
            let eixo_bruto = [0, 1, 2].map(|i| f64::from(fim[i]) - f64::from(inicio[i]));
            let comprimento = eixo_bruto.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !comprimento.is_finite() || comprimento as f32 <= FITA_MINIMA_M {
                return Conversao::ForaDaFaixa;
            }
            let eixo = eixo_bruto.map(|v| v / comprimento);
            let e = para_gltf_direcao(normalizar(direcao_emissao)).map(f64::from);
            let no_eixo = e[0] * eixo[0] + e[1] * eixo[1] + e[2] * eixo[2];
            let perpendicular = [0, 1, 2].map(|i| e[i] - no_eixo * eixo[i]);
            let tamanho = perpendicular.iter().map(|v| v * v).sum::<f64>().sqrt();
            if tamanho < PERPENDICULAR_MINIMA {
                return Conversao::Paralela;
            }
            Conversao::Entra(LuzCena::Fita {
                inicio,
                fim,
                emissao: perpendicular.map(|v| (v / tamanho) as f32),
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

    #[test]
    fn lumens_no_limite_passam_e_acima_ficam_de_fora() {
        let no_limite = luzes_da_foto(&[Luz::pontual([0.0; 3], 1.0e9, 4000.0)], [0.0; 3]);
        assert_eq!(no_limite.luzes.len(), 1);
        assert!(no_limite.avisos.is_empty());
        let acima = luzes_da_foto(&[Luz::pontual([0.0; 3], 1.0001e9, 4000.0)], [0.0; 3]);
        assert!(acima.luzes.is_empty());
        assert_eq!(
            acima.avisos,
            vec!["1 luz(es) com valor fora da faixa ficaram de fora".to_string()]
        );
    }

    #[test]
    fn fita_de_0_2_mm_fica_de_fora_e_a_de_0_3_mm_passa() {
        let curta = Luz::fita([0.0; 3], [0.2, 0.0, 0.0], [0.0, 1.0, 0.0], 1000.0, 4000.0);
        let r = luzes_da_foto(&[curta], [0.0; 3]);
        assert!(r.luzes.is_empty());
        assert_eq!(
            r.avisos,
            vec!["1 luz(es) com valor fora da faixa ficaram de fora".to_string()]
        );
        let passa = Luz::fita([0.0; 3], [0.3, 0.0, 0.0], [0.0, 1.0, 0.0], 1000.0, 4000.0);
        assert_eq!(luzes_da_foto(&[passa], [0.0; 3]).luzes.len(), 1);
    }

    #[test]
    fn fita_curta_longe_da_origem_passa_com_emissao_perpendicular() {
        // 0,5 mm a 5 m da origem: as pontas em f32 ainda dão um eixo bom, e a emissão sai perpendicular.
        let longe = Luz::fita(
            [5000.0, 5000.0, 2000.0],
            [5000.5, 5000.0, 2000.0],
            [0.0, 1.0, 0.0],
            1000.0,
            4000.0,
        );
        let r = luzes_da_foto(&[longe], [0.0; 3]);
        assert_eq!(r.luzes.len(), 1, "avisos: {:?}", r.avisos);
        let LuzCena::Fita {
            inicio,
            fim,
            emissao,
            ..
        } = r.luzes[0]
        else {
            panic!("tem de ser uma fita");
        };
        let eixo = [0, 1, 2].map(|i| f64::from(fim[i]) - f64::from(inicio[i]));
        let n = eixo.iter().map(|v| v * v).sum::<f64>().sqrt();
        let produto: f64 = (0..3).map(|i| f64::from(emissao[i]) * eixo[i] / n).sum();
        assert!(produto.abs() < 1e-6, "emissão não perpendicular: {produto}");
    }

    #[test]
    fn valores_de_cor_fora_da_faixa_ficam_de_fora() {
        // Cor acima de 100 não entra no leitor; cor de 100 entra.
        assert!(dentro(100.0, 0.0, COR_MAXIMA));
        assert!(!dentro(100.5, 0.0, COR_MAXIMA));
        assert!(!dentro(f32::NAN, 0.0, COR_MAXIMA));
        // Cone com abertura quase zero: a transição mínima de 1e-4 no cosseno mantém cos_corte < cos_interno
        // em f32, então o cone passa (o caso de empate não sai de uma luz válida).
        let cone = Luz::spot(
            [0.0, 0.0, 2000.0],
            [0.0, 0.0, -1.0],
            1.0e-6,
            0.4,
            1000.0,
            4000.0,
        );
        assert_eq!(luzes_da_foto(&[cone], [0.0; 3]).luzes.len(), 1);
    }

    #[test]
    fn posicao_que_nao_e_finita_em_f32_fica_de_fora() {
        // 1e42 mm é 1e39 m, acima do máximo de f32 (3,4e38): vira infinito depois da conversão para metros.
        let pontual = Luz::pontual([1.0e42, 0.0, 0.0], 100.0, 4000.0);
        let r = luzes_da_foto(&[pontual], [0.0; 3]);
        assert!(r.luzes.is_empty());
        assert_eq!(
            r.avisos,
            vec!["1 luz(es) com valor fora da faixa ficaram de fora".to_string()]
        );
        let spot = Luz::spot(
            [1.0e42, 0.0, 2000.0],
            [0.0, 0.0, -1.0],
            60.0,
            0.4,
            1000.0,
            4000.0,
        );
        assert!(luzes_da_foto(&[spot], [0.0; 3]).luzes.is_empty());
        let fita = Luz::fita(
            [1.0e42, 0.0, 0.0],
            [2.0e42, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1000.0,
            4000.0,
        );
        let r = luzes_da_foto(&[fita], [0.0; 3]);
        assert!(r.luzes.is_empty());
        assert_eq!(
            r.avisos,
            vec!["1 luz(es) com valor fora da faixa ficaram de fora".to_string()]
        );
    }

    #[test]
    fn teto_de_candelas_do_spot() {
        // Lúmens enormes dão candelas acima de 1e9: a luz fica de fora; a luz normal passa.
        let grande = Luz::spot(
            [0.0, 0.0, 2000.0],
            [0.0, 0.0, -1.0],
            60.0,
            0.4,
            1.0e10,
            4000.0,
        );
        let r = luzes_da_foto(&[grande], [0.0; 3]);
        assert!(r.luzes.is_empty());
        assert_eq!(
            r.avisos,
            vec!["1 luz(es) com valor fora da faixa ficaram de fora".to_string()]
        );
        let normal = Luz::spot(
            [0.0, 0.0, 2000.0],
            [0.0, 0.0, -1.0],
            60.0,
            0.4,
            1000.0,
            4000.0,
        );
        assert_eq!(luzes_da_foto(&[normal], [0.0; 3]).luzes.len(), 1);
    }

    #[test]
    fn teto_de_lumens_da_fita() {
        // Um metro de fita com 1e9 lúmens por metro (total 1e9, no limite) passa; 1,1e9 fica de fora.
        let no_limite = Luz::fita([0.0; 3], [1000.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0e9, 4000.0);
        assert_eq!(luzes_da_foto(&[no_limite], [0.0; 3]).luzes.len(), 1);
        let acima = Luz::fita([0.0; 3], [1000.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.1e9, 4000.0);
        let r = luzes_da_foto(&[acima], [0.0; 3]);
        assert!(r.luzes.is_empty());
        assert_eq!(
            r.avisos,
            vec!["1 luz(es) com valor fora da faixa ficaram de fora".to_string()]
        );
    }
}
