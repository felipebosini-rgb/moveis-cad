//! A cena da janela "Caminho da fresa": o que cada chapa tem para desenhar e as contas ao lado, sem
//! interface.
//!
//! Sai da trajetória neutra ([`crate::trajetoria`]), a mesma que o conferidor compara com o texto do G-code:
//! o desenho mostra o que o programa faz. Com erro, a cena traz o que deu para montar, as peças marcadas e
//! os motivos; **ela nunca vira programa de máquina**.
//!
//! Coordenadas da chapa, em micrômetros: X no comprimento, Y na largura, zero embaixo à esquerda, vista de
//! cima. Quem inverte o Y para a tela é quem desenha.
//!
//! # As contas
//!
//! - Comprimento de corte: o caminho do centro da ferramenta no espaço, com a descida e a rampa. O arco e a
//!   hélice saem do ângulo, não dos pontos do desenho.
//! - Tempo de corte: a soma de comprimento / avanço de cada movimento. A viagem rápida, a troca e o fuso não
//!   entram: o cadastro não tem a velocidade deles.
//! - Cada operação é arredondada ao micrômetro e ao milissegundo; a ferramenta soma as operações.

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use modelo::{Material, OrigemUsinagem, Projeto};

use crate::maquina::Ferramenta;
use crate::peca::PecaFabricacao;
use crate::perfil::Perfil;
use crate::plano_corte::ChapaDoPlano;
use crate::saida_gcode::gcode_das_trajetorias;
use crate::trajetoria::{
    Movimento, Operacao, TipoDeOperacao, TrajetoriaDaChapa, colocar, linhas_da_peca,
    previa_para_desenhar, segura_a_trajetoria,
};
use crate::verificacao::Verificacao;

/// Quanto o desenho de um arco pode se afastar do arco de verdade, em micrômetros (0,02 mm). Só o desenho:
/// o comprimento e o tempo usam o ângulo.
pub const ERRO_DE_CORDA_UM: i64 = 20;

/// Arco com as pontas a até isto uma da outra (µm) é uma reta: o gerador do G-code faz o mesmo
/// ([`escrever_programa`](crate::gcode::escrever_programa)), porque o arredondamento pode ter trocado a ordem
/// das pontas, e o ângulo daria uma volta inteira que não existe.
const PONTAS_JUNTAS_UM: i64 = 50;

/// Ponto da chapa, em micrômetros.
pub type Ponto = (i64, i64);

/// O que a janela mostra de um projeto com um perfil.
#[derive(Clone, Debug, PartialEq)]
pub struct CenaDoCaminho {
    /// `false` quando nem o plano de corte sai: não há chapa a mostrar, só os `motivos`.
    pub tem_plano: bool,
    /// Uma por chapa do plano, na ordem dele.
    pub chapas: Vec<CenaDaChapa>,
    /// Os erros que seguram o G-code, com o texto e a ordem da conferência. Vazio = nada o segura.
    pub motivos: Vec<Verificacao>,
}

/// Uma chapa vista de cima.
#[derive(Clone, Debug, PartialEq)]
pub struct CenaDaChapa {
    pub material: String,
    /// Tamanho da chapa inteira, em micrômetros.
    pub comprimento: i64,
    pub largura: i64,
    pub espessura: i64,
    pub pecas: Vec<PecaDaCena>,
    /// Na ordem da máquina. Vazio quando o caminho da chapa não se montou.
    pub operacoes: Vec<OperacaoDaCena>,
    /// As ferramentas da chapa, na ordem de uso.
    pub ferramentas: Vec<FerramentaDaCena>,
}

/// Uma peça como ela sai da chapa: já girada e com os recortes.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaDaCena {
    pub numero: String,
    /// O contorno fechado, sem repetir o primeiro ponto.
    pub contorno: Vec<Ponto>,
    /// Os recortes de dentro.
    pub recortes: Vec<Vec<Ponto>>,
    /// Um dos `motivos` é desta peça, da ferragem dela ou do móvel dela.
    pub com_erro: bool,
}

/// Uma operação da máquina.
#[derive(Clone, Debug, PartialEq)]
pub struct OperacaoDaCena {
    pub tipo: TipoDeOperacao,
    pub peca: String,
    /// A posição da ferramenta no cadastro (o T).
    pub ferramenta: u32,
    /// O ponto mais fundo, em micrômetros abaixo do topo da chapa.
    pub fundo: i64,
    /// Comprimento de corte, em micrômetros.
    pub comprimento: i64,
    /// Tempo de corte, em milissegundos.
    pub tempo_ms: i64,
    /// Por onde o centro da ferramenta passa, em ordem.
    pub tracos: Vec<Traco>,
    /// Onde a ferramenta está quando a operação acaba.
    pub fim: Ponto,
}

/// Um pedaço contínuo do caminho. Um corte com um ponto só é a ferramenta descendo no lugar (o furo de broca):
/// desenha-se com o diâmetro dela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Traco {
    pub tipo: TipoDeTraco,
    pub pontos: Vec<Ponto>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeTraco {
    Corte,
    /// Deslocamento rápido, por cima da chapa. O que leva à primeira operação da chapa, e à primeira depois de
    /// cada troca de ferramenta, não aparece: não se sabe de onde a máquina vem.
    Viagem,
}

/// Quanto uma ferramenta corta na chapa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FerramentaDaCena {
    /// A posição no cadastro (o T).
    pub posicao: u32,
    /// Índice em `maquina.ferramentas`: o mesmo em todas as chapas, serve para a cor.
    pub indice: usize,
    pub nome: String,
    /// Em micrômetros.
    pub diametro: i64,
    /// Comprimento de corte, em micrômetros.
    pub comprimento: i64,
    /// Tempo de corte, em milissegundos.
    pub tempo_ms: i64,
}

/// Monta a cena do projeto com a máquina do perfil. A trajetória e o programa são montados uma vez só, e o
/// programa só para se saber o que o segura: ele não sai daqui.
pub fn cena_do_caminho(projeto: &Projeto, perfil: &Perfil) -> CenaDoCaminho {
    let mut previa = previa_para_desenhar(projeto, perfil);
    let ferramentas: &[Ferramenta] = perfil
        .maquina
        .as_ref()
        .map_or(&[], |m| m.ferramentas.as_slice());
    let mut chapas: Vec<CenaDaChapa> = Vec::new();
    // O índice de cada peça desenhada, para marcar as que têm erro depois do G-code.
    let mut indices: Vec<Vec<usize>> = Vec::new();
    for (i, chapa) in previa.plano.iter().flat_map(|p| &p.chapas).enumerate() {
        let trajetoria = previa.chapas.iter().find(|t| t.chapa == i);
        chapas.push(cena_da_chapa(
            perfil,
            chapa,
            &previa.pecas,
            trajetoria,
            ferramentas,
        ));
        indices.push(chapa.pecas.iter().map(|p| p.indice).collect());
    }
    let tem_plano = previa.plano.is_some();
    let pecas = std::mem::take(&mut previa.pecas);
    let mut com_erro = std::mem::take(&mut previa.pecas_com_erro);
    let mut fora_do_curso = Vec::new();
    let saida = gcode_das_trajetorias(projeto, perfil, previa.em_trajetorias(), &mut fora_do_curso);
    let mut motivos: Vec<Verificacao> = saida
        .verificacoes
        .into_iter()
        .filter(segura_a_trajetoria)
        .collect();
    // A ordem da conferência (aqui só há erros).
    motivos.sort_by(|a, b| {
        (a.codigo, &a.numero_peca, &a.mensagem).cmp(&(b.codigo, &b.numero_peca, &b.mensagem))
    });
    for motivo in &motivos {
        com_erro.extend(pecas_do_achado(projeto, &pecas, motivo));
    }
    for (i, (chapa, indices)) in chapas.iter_mut().zip(&indices).enumerate() {
        for (peca, indice) in chapa.pecas.iter_mut().zip(indices) {
            peca.com_erro = com_erro.contains(indice)
                || fora_do_curso
                    .iter()
                    .any(|(c, numero)| *c == i && *numero == peca.numero);
        }
    }
    CenaDoCaminho {
        tem_plano,
        chapas,
        motivos,
    }
}

/// As peças (índices) de que um achado fala: a dele, senão as que a ferragem fura, senão as do móvel. Vazio
/// quando ele é do projeto ou do perfil inteiro. No `FB026`, todas as peças a definir do móvel (a `chapa`
/// dele é só a primeira, para a tela mostrar).
fn pecas_do_achado(
    projeto: &Projeto,
    pecas: &[PecaFabricacao],
    v: &Verificacao,
) -> BTreeSet<usize> {
    if v.codigo == "FB026" {
        return pecas
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                Some(p.movel) == v.movel
                    && projeto
                        .materiais()
                        .obter(p.material)
                        .is_some_and(Material::a_definir)
            })
            .map(|(i, _)| i)
            .collect();
    }
    let da_ferragem = |p: &PecaFabricacao, item| {
        p.usinagens.iter().any(|u| match u.origem() {
            OrigemUsinagem::Ferragem(id) => projeto
                .ferragens()
                .obter(id)
                .is_some_and(|f| f.item == item),
            _ => false,
        })
    };
    pecas
        .iter()
        .enumerate()
        .filter(|(_, p)| match (v.chapa, v.ferragem, v.movel) {
            (Some(chapa), _, _) => p.chapa == chapa,
            (None, Some(item), _) => da_ferragem(p, item),
            (None, None, Some(movel)) => p.movel == movel,
            (None, None, None) => false,
        })
        .map(|(i, _)| i)
        .collect()
}

fn cena_da_chapa(
    perfil: &Perfil,
    chapa: &ChapaDoPlano,
    pecas: &[PecaFabricacao],
    trajetoria: Option<&TrajetoriaDaChapa>,
    ferramentas: &[Ferramenta],
) -> CenaDaChapa {
    let pecas = chapa
        .pecas
        .iter()
        .map(|posicao| {
            let colocada = colocar(perfil, &pecas[posicao.indice], posicao, chapa.refilo);
            let (contorno, recortes) = linhas_da_peca(&colocada);
            PecaDaCena {
                numero: posicao.numero.clone(),
                contorno,
                recortes,
                com_erro: false,
            }
        })
        .collect();
    let mut operacoes: Vec<OperacaoDaCena> = Vec::new();
    for op in trajetoria.iter().flat_map(|t| &t.operacoes) {
        // De onde a máquina vem para a primeira operação da chapa, e para a primeira depois de cada troca de
        // ferramenta (inclusive a que volta), só ela sabe: a troca pode levar ao magazine, e as linhas do perfil a
        // qualquer lugar (o G-code também esquece a posição ali). Não há viagem.
        let de = operacoes
            .last()
            .filter(|o| o.ferramenta == op.ferramenta)
            .map(|o| o.fim);
        operacoes.push(cena_da_operacao(op, de));
    }
    CenaDaChapa {
        material: chapa.nome_material.clone(),
        comprimento: i64::from(chapa.comprimento.um()),
        largura: i64::from(chapa.largura.um()),
        espessura: i64::from(chapa.espessura.um()),
        pecas,
        ferramentas: somar_por_ferramenta(&operacoes, ferramentas),
        operacoes,
    }
}

fn somar_por_ferramenta(
    operacoes: &[OperacaoDaCena],
    cadastro: &[Ferramenta],
) -> Vec<FerramentaDaCena> {
    let mut usadas: Vec<FerramentaDaCena> = Vec::new();
    for op in operacoes {
        if let Some(f) = usadas.iter_mut().find(|f| f.posicao == op.ferramenta) {
            f.comprimento += op.comprimento;
            f.tempo_ms += op.tempo_ms;
            continue;
        }
        // A trajetória só usa ferramenta do cadastro.
        let Some((indice, f)) = cadastro
            .iter()
            .enumerate()
            .find(|(_, f)| f.posicao == op.ferramenta)
        else {
            continue;
        };
        usadas.push(FerramentaDaCena {
            posicao: f.posicao,
            indice,
            nome: f.nome.clone(),
            diametro: i64::from(f.diametro.um()),
            comprimento: op.comprimento,
            tempo_ms: op.tempo_ms,
        });
    }
    usadas
}

/// A operação a partir de `de`, onde a anterior acabou (`None` = a primeira da chapa ou depois de
/// uma troca de ferramenta: não se sabe).
fn cena_da_operacao(op: &Operacao, de: Option<Ponto>) -> OperacaoDaCena {
    let mut tracos: Vec<Traco> = Vec::new();
    // Onde a ferramenta está: o ponto visto de cima e a altura. A altura só conta num corte, que vem sempre
    // depois de um rápido da mesma operação.
    let mut atual: Option<(Ponto, i64)> = de.map(|p| (p, 0));
    let (mut comprimento, mut tempo_ms, mut fundo) = (0.0_f64, 0.0_f64, 0_i64);
    for m in &op.movimentos {
        let (tipo, fim, z, avanco) = match *m {
            Movimento::Rapido { x, y, z } => (TipoDeTraco::Viagem, (x, y), z, 0),
            Movimento::Corte { x, y, z, avanco }
            | Movimento::Arco {
                x, y, z, avanco, ..
            } => (TipoDeTraco::Corte, (x, y), z, avanco),
        };
        fundo = fundo.max(-z);
        if let Some((inicio, z_inicial)) = atual {
            let arco = Arco::de(inicio, m);
            if tipo == TipoDeTraco::Corte {
                let plano = arco
                    .as_ref()
                    .map_or_else(|| distancia(inicio, fim), |a| a.raio * a.varrido.abs());
                let trecho = plano.hypot((z - z_inicial) as f64);
                comprimento += trecho;
                if avanco > 0 {
                    // (µm / 1000) / (mm/min) dá minutos; vezes 60 000, milissegundos.
                    tempo_ms += trecho * 60.0 / f64::from(avanco);
                }
            }
            let passos = arco.map_or_else(Vec::new, |a| a.pontos_do_meio());
            desenhar(&mut tracos, tipo, inicio, passos.into_iter().chain([fim]));
        }
        atual = Some((fim, z));
    }
    OperacaoDaCena {
        tipo: op.tipo,
        peca: op.peca.clone(),
        ferramenta: op.ferramenta,
        fundo,
        comprimento: comprimento.round() as i64,
        tempo_ms: tempo_ms.round() as i64,
        tracos,
        fim: atual.map_or((0, 0), |(p, _)| p),
    }
}

/// Continua o último traço, ou começa outro se o tipo mudou. Subir e descer no lugar não aparece de cima: a
/// viagem parada some, e a broca que desce em passadas é um ponto só.
fn desenhar(
    tracos: &mut Vec<Traco>,
    tipo: TipoDeTraco,
    inicio: Ponto,
    pontos: impl Iterator<Item = Ponto>,
) {
    let andou: Vec<Ponto> = pontos
        .scan(inicio, |antes, p| Some((std::mem::replace(antes, p), p)))
        .filter(|(antes, p)| antes != p)
        .map(|(_, p)| p)
        .collect();
    if tipo == TipoDeTraco::Viagem && andou.is_empty() {
        return;
    }
    match tracos.last_mut() {
        Some(t) if t.tipo == tipo && t.pontos.last() == Some(&inicio) => t.pontos.extend(andou),
        _ => {
            let mut pontos = vec![inicio];
            pontos.extend(andou);
            tracos.push(Traco { tipo, pontos });
        }
    }
}

fn distancia(a: Ponto, b: Ponto) -> f64 {
    ((b.0 - a.0) as f64).hypot((b.1 - a.1) as f64)
}

/// Um arco visto de cima, em micrômetros e radianos.
struct Arco {
    centro: (f64, f64),
    raio: f64,
    /// Ângulo do começo.
    de: f64,
    /// Quanto gira: positivo no anti-horário.
    varrido: f64,
}

impl Arco {
    /// `None` para o que não é arco e para o de pontas juntas (ver [`PONTAS_JUNTAS_UM`]).
    fn de((x0, y0): Ponto, m: &Movimento) -> Option<Arco> {
        let Movimento::Arco {
            x,
            y,
            cx,
            cy,
            horario,
            ..
        } = *m
        else {
            return None;
        };
        if distancia((x0, y0), (x, y)) <= PONTAS_JUNTAS_UM as f64 {
            return None;
        }
        let angulo = |x: i64, y: i64| ((y - cy) as f64).atan2((x - cx) as f64);
        let (de, ate) = (angulo(x0, y0), angulo(x, y));
        // As pontas são arredondadas ao micrômetro, cada uma para um lado: vale o raio médio.
        let raio = (distancia((cx, cy), (x0, y0)) + distancia((cx, cy), (x, y))) / 2.0;
        let varrido = if horario {
            -(de - ate).rem_euclid(TAU)
        } else {
            (ate - de).rem_euclid(TAU)
        };
        Some(Arco {
            centro: (cx as f64, cy as f64),
            raio,
            de,
            varrido,
        })
    }

    /// Os pontos entre as duas pontas, com a corda a no máximo [`ERRO_DE_CORDA_UM`] do arco.
    fn pontos_do_meio(&self) -> Vec<Ponto> {
        let erro = (ERRO_DE_CORDA_UM as f64).min(self.raio);
        // O arredondamento do ponto gasta até 1 µm do erro.
        let passo = 2.0 * (1.0 - (erro - 1.0).max(0.5) / self.raio.max(1.0)).acos();
        let n = (self.varrido.abs() / passo).ceil().clamp(1.0, 10_000.0) as i32;
        (1..n)
            .map(|k| {
                let a = self.de + self.varrido * f64::from(k) / f64::from(n);
                let (x, y) = (
                    self.centro.0 + self.raio * a.cos(),
                    self.centro.1 + self.raio * a.sin(),
                );
                (x.round() as i64, y.round() as i64)
            })
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::maquina::TipoFerramenta;
    use crate::testes_comuns::mm;
    use std::f64::consts::PI;

    fn op(movimentos: Vec<Movimento>) -> Operacao {
        Operacao {
            tipo: TipoDeOperacao::Contorno,
            ferramenta: 1,
            peca: "A-01-01".to_owned(),
            movimentos,
        }
    }

    fn rapido(x: i64, y: i64) -> Movimento {
        Movimento::Rapido { x, y, z: 10_000 }
    }

    fn corte(x: i64, y: i64, z: i64, avanco: u32) -> Movimento {
        Movimento::Corte { x, y, z, avanco }
    }

    fn cortes(o: &OperacaoDaCena) -> Vec<&Vec<Ponto>> {
        o.tracos
            .iter()
            .filter(|t| t.tipo == TipoDeTraco::Corte)
            .map(|t| &t.pontos)
            .collect()
    }

    #[test]
    fn reta_desce_e_corta() {
        // 10 mm de descida até o topo mais 5 dentro, a 1000 mm/min: 15 mm, 900 ms. Depois 300 mm a 6000
        // mm/min: 3000 ms.
        let o = cena_da_operacao(
            &op(vec![
                rapido(0, 0),
                corte(0, 0, -5_000, 1_000),
                corte(300_000, 0, -5_000, 6_000),
                rapido(300_000, 0),
            ]),
            None,
        );
        assert_eq!(
            (o.comprimento, o.tempo_ms, o.fundo),
            (315_000, 3_900, 5_000)
        );
        assert_eq!(cortes(&o), [&vec![(0, 0), (300_000, 0)]]);
        assert_eq!(o.tracos.len(), 1, "subir no lugar não é viagem");
        assert_eq!(o.fim, (300_000, 0));
    }

    #[test]
    fn furo_em_passadas_e_um_ponto_e_conta_cada_descida() {
        // Fundo de 12 mm em 3 passadas, sempre a partir de 10 mm acima: 14 + 18 + 22 = 54 mm. A 3000
        // mm/min: 1080 ms.
        let mut m = vec![rapido(7_000, 9_000)];
        for z in [-4_000, -8_000, -12_000] {
            m.push(corte(7_000, 9_000, z, 3_000));
            m.push(rapido(7_000, 9_000));
        }
        let o = cena_da_operacao(&op(m), Some((1_000, 1_000)));
        assert_eq!(
            (o.comprimento, o.tempo_ms, o.fundo),
            (54_000, 1_080, 12_000)
        );
        assert_eq!(cortes(&o), [&vec![(7_000, 9_000)]]);
        // E a viagem até ele, desde a operação anterior.
        assert_eq!(
            o.tracos[0],
            Traco {
                tipo: TipoDeTraco::Viagem,
                pontos: vec![(1_000, 1_000), (7_000, 9_000)]
            }
        );
    }

    fn arco(horario: bool, (x, y): Ponto, z: i64) -> Movimento {
        Movimento::Arco {
            x,
            y,
            z,
            cx: 0,
            cy: 0,
            horario,
            avanco: 6_000,
        }
    }

    #[test]
    fn arco_de_90_graus_nos_dois_sentidos() {
        // Raio de 100 mm: um quarto de volta é 157,080 mm; o outro sentido, três quartos, 471,239 mm.
        let de = |horario| {
            cena_da_operacao(
                &op(vec![
                    rapido(100_000, 0),
                    corte(100_000, 0, 0, 6_000),
                    arco(horario, (0, 100_000), 0),
                ]),
                None,
            )
        };
        let curto = de(false);
        assert_eq!(curto.comprimento, 10_000 + 157_080);
        // 167,0796 mm a 100 mm/s.
        assert_eq!(curto.tempo_ms, 1_671);
        assert_eq!(de(true).comprimento, 10_000 + 471_239);
        // O desenho passa pelo quadrante certo, com as pontas exatas, e a corda perto do arco.
        for (cena, lado) in [(curto, 1), (de(true), -1)] {
            let pontos = cortes(&cena)[0];
            assert_eq!(pontos.first(), Some(&(100_000, 0)));
            assert_eq!(pontos.last(), Some(&(0, 100_000)));
            assert_eq!(pontos[1].1.signum(), lado);
            for par in pontos.windows(2) {
                let meio = ((par[0].0 + par[1].0) / 2, (par[0].1 + par[1].1) / 2);
                let falta = 100_000.0 - distancia((0, 0), meio);
                assert!(falta <= ERRO_DE_CORDA_UM as f64 + 1.0, "corda a {falta} µm");
            }
        }
    }

    #[test]
    fn helice_e_rampa_contam_a_descida() {
        // Meia volta de raio 10 mm (31,4159 mm) descendo 5 mm: raiz(31,4159² + 5²) = 31,8113 mm.
        let o = cena_da_operacao(
            &op(vec![
                rapido(10_000, 0),
                corte(10_000, 0, 0, 6_000),
                arco(false, (-10_000, 0), -5_000),
            ]),
            None,
        );
        assert_eq!(o.comprimento, 10_000 + 31_811);
        assert_eq!(o.fundo, 5_000);
        // Rampa: 40 mm no plano e 30 de descida são 50 mm.
        let o = cena_da_operacao(
            &op(vec![
                rapido(0, 0),
                corte(0, 0, 0, 3_000),
                corte(40_000, 0, -30_000, 3_000),
            ]),
            None,
        );
        assert_eq!((o.comprimento, o.tempo_ms), (60_000, 1_200));
    }

    #[test]
    fn arco_de_pontas_juntas_nao_vira_uma_volta_inteira() {
        // O arredondamento pôs o fim 3 µm antes do começo: pelo ângulo seria quase a volta toda (62 mm).
        let o = cena_da_operacao(
            &op(vec![
                rapido(10_000, 0),
                corte(10_000, 0, 0, 6_000),
                arco(false, (10_000, -3), 0),
            ]),
            None,
        );
        assert_eq!(o.comprimento, 10_003);
        assert_eq!(cortes(&o), [&vec![(10_000, 0), (10_000, -3)]]);
    }

    #[test]
    fn volta_em_dois_meios_arcos_fecha_o_circulo() {
        let o = cena_da_operacao(
            &op(vec![
                rapido(10_000, 0),
                corte(10_000, 0, 0, 6_000),
                arco(true, (-10_000, 0), 0),
                arco(true, (10_000, 0), 0),
            ]),
            None,
        );
        assert_eq!(o.comprimento, 10_000 + (TAU * 10_000.0).round() as i64);
        let pontos = cortes(&o)[0];
        assert_eq!(pontos.first(), pontos.last());
        // Polígono de n lados inscrito: a área diz se o círculo foi desenhado inteiro.
        let dobro: i64 = pontos
            .windows(2)
            .map(|p| p[0].0 * p[1].1 - p[1].0 * p[0].1)
            .sum();
        let area = (dobro as f64 / 2.0).abs();
        assert!((area / (PI * 1e8) - 1.0).abs() < 0.005, "{area}");
    }

    #[test]
    fn duas_ferramentas_somam_separadas_na_ordem_de_uso() {
        let cadastro = |posicao: u32, nome: &str, d: f64| Ferramenta {
            posicao,
            nome: nome.to_owned(),
            tipo: TipoFerramenta::Fresa,
            diametro: mm(d),
            comprimento_util: mm(20.0),
            profundidade_por_passada: mm(5.0),
            avanco_de_entrada: 1_000,
            avanco_de_corte: 1_000,
            rotacao: 18_000,
            usos: vec![],
        };
        let ferramentas = [cadastro(1, "Fresa 6", 6.0), cadastro(7, "Broca 5", 5.0)];
        let com = |t: u32, ate: i64, avanco| {
            let mut o = op(vec![rapido(0, 0), corte(ate, 0, 10_000, avanco)]);
            o.ferramenta = t;
            cena_da_operacao(&o, None)
        };
        // T7: 100 mm a 6000 (1 s) e 50 mm a 3000 (1 s). T1: 200 mm a 6000 (2 s).
        let soma = somar_por_ferramenta(
            &[
                com(7, 100_000, 6_000),
                com(1, 200_000, 6_000),
                com(7, 50_000, 3_000),
            ],
            &ferramentas,
        );
        let resumo: Vec<_> = soma
            .iter()
            .map(|f| (f.posicao, f.indice, f.diametro, f.comprimento, f.tempo_ms))
            .collect();
        assert_eq!(
            resumo,
            [(7, 1, 5_000, 150_000, 2_000), (1, 0, 6_000, 200_000, 2_000)]
        );
    }
}
