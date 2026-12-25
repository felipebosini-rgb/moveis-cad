//! Balões com o número da peça nas vistas de marcenaria (D8, M4b): o exemplo de uma caixa com cinco peças
//! numeradas, o padrão desligado, a forma de cada número, a fresta entre portas, a regra de não tocar,
//! o teto de 400, o determinismo, os ids e a prancha.

mod comum_prancha;
mod comum_vistas;

use std::collections::{BTreeSet, HashSet};

use cad2d::prancha::{EstadoDaVista, gerar_vista, gerar_vista_para_saida};
use cad2d::vistas::rotulos::caixas_de_obstaculos;
use cad2d::vistas::{CodigoDeAviso, ParametrosVista, Vista, camadas, gerar_detalhe_de_marcenaria};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Ambiente, COR_POR_CAMADA, Chapa, ConteudoDaMarcenaria, Entidade2D, Forma2D, Id, Movel, Papel,
    Projeto, TipoDaVista, Transformacao, Uuid,
};

/// Tolerância para comparar coordenadas de desenho (mm).
const TOL: f64 = 1e-6;

/// Cor ACI do vermelho do "?" (o mesmo de `COR_A_DEFINIR`).
const VERMELHO: i32 = 1;

const IDENT: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Frente de cima para baixo, como a porta do helper `movel`: comprimento em X, largura em Z, espessura em -Y.
const DE_FRENTE: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
/// Comprimento em Z, largura em Y, espessura em -X (a lateral).
const DE_LADO: [[f64; 3]; 3] = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];

/// Numera as chapas do móvel pelo papel (a primeira de cada papel). O contador do móvel sobe antes.
fn numerar(p: &mut Projeto, m: Id<Movel>, numeros: &[(Papel, u32)]) {
    let ids: Vec<(Id<Chapa>, Papel)> = p
        .chapas_do_movel(m)
        .map(|(id, c)| (id, c.papel.clone()))
        .collect();
    p.transacao("numerar", |tx| {
        // O contador do móvel tem de passar do maior número dado (a transação recusa número fora dele).
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        for (id, papel) in ids {
            if let Some((_, n)) = numeros.iter().find(|(pp, _)| *pp == papel) {
                let n = *n;
                tx.alterar(id, |c: &mut Chapa| c.numero = n)?;
            }
        }
        Ok(())
    })
    .expect("numerar");
}

/// Caixa de 900 x 600 x 800 com as cinco peças do helper `movel` numeradas: base 1, tampo 2, lateral
/// esquerda 3, lateral direita 4, porta 5.
fn caixa_numerada() -> (Projeto, Id<Movel>) {
    let (mut p, m) = caixa_com_porta();
    numerar(
        &mut p,
        m,
        &[
            (Papel::Base, 1),
            (Papel::Tampo, 2),
            (Papel::LateralEsquerda, 3),
            (Papel::LateralDireita, 4),
            (Papel::Porta, 5),
        ],
    );
    (p, m)
}

/// A caixa do helper `movel` sem as chapas numeradas: só as cinco, de 900 x 600 x 800.
fn caixa_com_porta() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::identidade(),
        (900.0, 600.0, 800.0),
    );
    (p, m)
}

/// Uma chapa de `c` x `l` (espessura 18) de frente, com o canto em `(x, y, z)`.
fn frente(p: &mut Projeto, m: Id<Movel>, papel: Papel, c: f64, l: f64, pos: [f64; 3]) -> Id<Chapa> {
    let mat = material(p);
    inserir(p, chapa(m, mat, papel, c, l, rot(DE_FRENTE, pos)))
}

/// Os balões da vista: texto e centro das entidades de texto da camada `AX-TEXTO` que são um número ou "?".
fn baloes(v: &Vista) -> Vec<(String, (f64, f64))> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t)
                if e.comuns.camada == camadas::TEXTO
                    && (t.valor == "?"
                        || (!t.valor.is_empty()
                            && t.valor.chars().all(|c| c.is_ascii_digit()))) =>
            {
                Some((t.valor.clone(), (t.posicao.x, t.posicao.y)))
            }
            _ => None,
        })
        .collect()
}

/// Os números dos balões, ordenados (com "?" para o sem número).
fn numeros(v: &Vista) -> Vec<String> {
    let mut saida: Vec<String> = baloes(v).into_iter().map(|(t, _)| t).collect();
    saida.sort();
    saida
}

/// Os balões de uma vista, por texto.
fn centro_do(v: &Vista, texto: &str) -> (f64, f64) {
    let achados: Vec<_> = baloes(v).into_iter().filter(|(t, _)| t == texto).collect();
    assert_eq!(achados.len(), 1, "balão {texto}: {achados:?}");
    achados[0].1
}

/// Os segmentos da camada de texto (chamadas dos balões).
fn chamadas(v: &Vista) -> Vec<((f64, f64), (f64, f64))> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) if e.comuns.camada == camadas::TEXTO => {
                Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y)))
            }
            _ => None,
        })
        .collect()
}

/// A chamada que começa na borda do balão de centro `centro` (o raio do balão de um dígito, a escala 1:20:
/// 3 mm de papel vezes 20), se tem. Devolve (início, fim): o fim é a âncora.
fn chamada_que_sai_do_balao(v: &Vista, centro: (f64, f64)) -> Option<((f64, f64), (f64, f64))> {
    let raio = 3.0 * 20.0;
    chamadas(v).into_iter().find(|(ini, _)| {
        let d = ((ini.0 - centro.0).powi(2) + (ini.1 - centro.1).powi(2)).sqrt();
        (d - raio).abs() <= 1e-6
    })
}

fn gerar(p: &Projeto, m: Id<Movel>, conteudo: ConteudoDaMarcenaria, escala: f64) -> Vista {
    let par = ParametrosVista {
        escala,
        baloes: true,
        ..ParametrosVista::default()
    };
    gerar_detalhe_de_marcenaria(p, m, conteudo, &par)
}

fn externa(p: &Projeto, m: Id<Movel>, escala: f64) -> Vista {
    gerar(p, m, ConteudoDaMarcenaria::Externa, escala)
}

/// Meias dimensões do balão de um texto (mm de papel): "?" 3,6; até dois dígitos 3; mais, 3 + (n - 2).
fn meias(texto: &str) -> (f64, f64) {
    if texto == "?" {
        return (3.6, 3.6);
    }
    let n = texto.len();
    let a = if n <= 2 { 3.0 } else { 3.0 + (n - 2) as f64 };
    (a, 3.0)
}

/// A caixa de um balão no documento (centro mais as meias e a folga de 0,5 mm de papel).
fn caixa_do_balao(texto: &str, centro: (f64, f64), esc: f64) -> [f64; 4] {
    let (a, b) = meias(texto);
    let (a, b) = ((a + 0.5) * esc, (b + 0.5) * esc);
    [centro.0 - a, centro.1 - b, centro.0 + a, centro.1 + b]
}

fn sobrepoe(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// Se o segmento corta o interior da caixa (encostar na borda não conta). Amostragem fina é o bastante
/// para este teste: o motor usa a mesma regra exata.
fn segmento_corta(a: (f64, f64), b: (f64, f64), c: &[f64; 4]) -> bool {
    let n = 2000;
    (0..=n).any(|k| {
        let t = k as f64 / n as f64;
        let x = a.0 + (b.0 - a.0) * t;
        let y = a.1 + (b.1 - a.1) * t;
        c[0] + 1e-6 < x && x < c[2] - 1e-6 && c[1] + 1e-6 < y && y < c[3] - 1e-6
    })
}

#[test]
fn exemplo_da_caixa_numerada_tem_cinco_baloes_e_o_da_porta_no_centro() {
    let (p, m) = caixa_numerada();
    let v = externa(&p, m, 20.0);
    assert_eq!(numeros(&v), ["1", "2", "3", "4", "5"], "{:?}", baloes(&v));
    // A porta (5) aparece só na frontal: o centro dela é o centro da frente, (450, 400) em mm de papel
    // vezes a escala, e não tem chamada.
    let (x, y) = centro_do(&v, "5");
    assert!((x - 450.0).abs() <= TOL, "x = {x}");
    assert!((y - 400.0).abs() <= TOL, "y = {y}");
    // Base e lateral direita saem fora, com chamada; tampo e lateral esquerda ficam dentro.
    assert_eq!(chamadas(&v).len(), 2, "{:?}", chamadas(&v));
    // De quem são as duas chamadas: a da base (1) e a da lateral direita (4). Os três quadros, em mm de papel
    // (1:1 da caixa de 900 x 600 x 800 com folga de 240): frontal de x 0 a 900 e z 0 a 800; lateral de x 1140 a
    // 1740 e z 0 a 800; superior de x 0 a 900 e de -840 a -240 na vertical. A base (1) sai no lateral: o centro
    // dela (1440, 109) está na caixa do lateral, e a chamada chega à faixa dela (1440, 9). A lateral direita (4)
    // tem o centro (991, -540) fora dos três quadros, e a chamada chega ao quadro superior (891, -540). A lateral
    // esquerda (3) sai dentro, no lateral, em (1440, 400).
    let ancora_de = |t: &str| {
        let c = centro_do(&v, t);
        chamada_que_sai_do_balao(&v, c).map(|(_, fim)| fim)
    };
    assert_eq!(
        ancora_de("1"),
        Some((1440.0, 9.0)),
        "base: chamada até a faixa dela"
    );
    assert_eq!(
        ancora_de("4"),
        Some((891.0, -540.0)),
        "lateral direita: chamada até o superior"
    );
    assert_eq!(ancora_de("3"), None, "lateral esquerda sai dentro");
    assert_eq!(ancora_de("2"), None, "tampo sai dentro");
    assert_eq!(ancora_de("5"), None, "porta sai dentro");
    // Caixa de cada quadro: (x0, x1, y0, y1), em mm de papel.
    let frontal = (0.0, 900.0, 0.0, 800.0);
    let lateral = (1140.0, 1740.0, 0.0, 800.0);
    let superior = (0.0, 900.0, -840.0, -240.0);
    let dentro_do_quadro = |(x, y): (f64, f64), (x0, x1, y0, y1): (f64, f64, f64, f64)| {
        (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
    };
    let (x1, y1) = centro_do(&v, "1");
    let (x3, y3) = centro_do(&v, "3");
    assert!(
        dentro_do_quadro((x1, y1), lateral),
        "base no lateral: {x1}, {y1}"
    );
    assert!(
        dentro_do_quadro((x3, y3), lateral),
        "lateral esquerda no lateral: {x3}, {y3}"
    );
    assert!(
        (x3 - 1440.0).abs() <= TOL && (y3 - 400.0).abs() <= TOL,
        "lateral esquerda (3) sai em (1440, 400): {x3}, {y3}"
    );
    let (x4, y4) = centro_do(&v, "4");
    assert!(
        !dentro_do_quadro((x4, y4), frontal)
            && !dentro_do_quadro((x4, y4), lateral)
            && !dentro_do_quadro((x4, y4), superior),
        "centro da lateral direita fora dos três quadros, inclusive o superior: {x4}, {y4}"
    );
    // O tampo (2) sai na superior: a sua área visível lá é a maior. Na frontal ele é só uma faixa de 18 mm,
    // e o centro dele não pode cair no retângulo da frontal (0 a 900 em x, 0 a 800 em z).
    let (tx, ty) = centro_do(&v, "2");
    assert!(
        !((0.0..=900.0).contains(&tx) && (0.0..=800.0).contains(&ty)),
        "tampo na frontal: {tx}, {ty}"
    );
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::EtiquetaSemLugar)
    );
    assert_eq!(v.origens.len(), 5);
}

#[test]
fn com_baloes_desligados_a_vista_e_a_mesma_sem_nenhum_balao() {
    let (p, m) = caixa_numerada();
    let sem = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::Externa,
        &ParametrosVista {
            escala: 20.0,
            ..ParametrosVista::default()
        },
    );
    assert!(baloes(&sem).is_empty());
    assert!(sem.origens.is_empty());
    let com = externa(&p, m, 20.0);
    let ids_sem: HashSet<Id<Entidade2D>> = sem.documento.modelo.iter().map(|e| e.id).collect();
    // As entidades que o balão acrescenta são as de id novo; as outras saem na mesma ordem.
    let mantidas: Vec<&Entidade2D> = com
        .documento
        .modelo
        .iter()
        .filter(|e| ids_sem.contains(&e.id))
        .collect();
    let so_sem: Vec<&Entidade2D> = sem.documento.modelo.iter().collect();
    assert_eq!(mantidas.len(), so_sem.len());
    for (a, b) in mantidas.iter().zip(&so_sem) {
        assert_eq!(a, b);
    }
    assert!(com.documento.modelo.len() > sem.documento.modelo.len());
}

#[test]
fn formas_do_numero_zero_sete_e_cento_e_vinte_e_tres() {
    let (mut p, m) = caixa_com_porta();
    numerar(
        &mut p,
        m,
        &[
            (Papel::Base, 0),
            (Papel::Tampo, 7),
            (Papel::LateralEsquerda, 123),
        ],
    );
    // A transação dá número às chapas com `numero` 0; a peça sem número entra pelo arquivo, como o
    // arquivo antigo a guardou (o mesmo truque de `marcenaria_externa.rs`).
    let base = p
        .chapas_do_movel(m)
        .find(|(_, c)| c.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("base");
    let p = com_chapa_sem_numero(&p, base);
    let esc = 20.0;
    let v = externa(&p, m, esc);
    // "?": dois círculos concêntricos de 3,0 e 3,6 mm de papel, tudo em vermelho.
    let (cx, cy) = centro_do(&v, "?");
    let circulos: Vec<(f64, f64, i32)> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Circulo(c)
                if e.comuns.camada == camadas::TEXTO
                    && (c.centro.x - cx).abs() <= TOL
                    && (c.centro.y - cy).abs() <= TOL =>
            {
                Some((c.raio, 0.0, e.comuns.cor))
            }
            _ => None,
        })
        .collect();
    let raios: Vec<f64> = {
        let mut r: Vec<f64> = circulos.iter().map(|c| c.0).collect();
        r.sort_by(f64::total_cmp);
        r
    };
    assert_eq!(raios.len(), 2, "{circulos:?}");
    assert!((raios[0] - 3.0 * esc).abs() <= TOL);
    assert!((raios[1] - 3.6 * esc).abs() <= TOL);
    assert!(circulos.iter().all(|c| c.2 == VERMELHO));
    let texto_do_zero = v
        .documento
        .modelo
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Texto(t) if t.valor == "?"))
        .expect("texto ?");
    assert_eq!(texto_do_zero.comuns.cor, VERMELHO);
    // 7: um círculo de 3,0 mm de papel, com a cor da camada. Sem chamada não há ponto da âncora
    // (`balao_sem_chamada_nao_tem_ponto`), então o único círculo do centro é o balão.
    let (sx, sy) = centro_do(&v, "7");
    let do_sete: Vec<(f64, i32)> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Circulo(c)
                if e.comuns.camada == camadas::TEXTO
                    && c.raio > 1.0 * esc
                    && (c.centro.x - sx).abs() <= TOL
                    && (c.centro.y - sy).abs() <= TOL =>
            {
                Some((c.raio, e.comuns.cor))
            }
            _ => None,
        })
        .collect();
    assert_eq!(do_sete.len(), 1, "{do_sete:?}");
    assert!((do_sete[0].0 - 3.0 * esc).abs() <= TOL);
    assert_eq!(do_sete[0].1, COR_POR_CAMADA);
    // 123: cápsula fechada, meia largura de 4 mm de papel, texto de 2,5 mm de papel.
    let (tx, _) = centro_do(&v, "123");
    let capsula = v
        .documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Polilinha(pl)
                if e.comuns.camada == camadas::TEXTO
                    && pl.fechada
                    && pl.vertices.len() == 18
                    && pl
                        .vertices
                        .iter()
                        .all(|vt| (vt.x - tx).abs() <= 4.0 * esc + TOL) =>
            {
                Some(pl.clone())
            }
            _ => None,
        })
        .expect("cápsula do 123");
    let xs: Vec<f64> = capsula.vertices.iter().map(|vt| vt.x).collect();
    let largura = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - xs.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((largura - 8.0 * esc).abs() <= 1e-6, "largura {largura}");
    let altura_do_texto = v
        .documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Texto(t) if t.valor == "123" => Some(t.altura),
            _ => None,
        })
        .expect("texto 123");
    assert!(
        (altura_do_texto - 2.5 * esc).abs() <= TOL,
        "{altura_do_texto}"
    );
}

#[test]
fn interna_leva_so_as_peças_do_trecho_sem_porta_nem_gaveta() {
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    let gaveta = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::FrenteGaveta,
            800.0,
            150.0,
            rot(DE_FRENTE, [50.0, 0.0, 300.0]),
        ),
    );
    let prateleira = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            864.0,
            600.0,
            rot(IDENT, [18.0, 0.0, 400.0]),
        ),
    );
    numerar(
        &mut p,
        m,
        &[
            (Papel::Base, 1),
            (Papel::Tampo, 2),
            (Papel::LateralEsquerda, 3),
            (Papel::LateralDireita, 4),
            (Papel::Porta, 5),
        ],
    );
    p.transacao("numerar gaveta e prateleira", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(gaveta, |c: &mut Chapa| c.numero = 6)?;
        tx.alterar(prateleira, |c: &mut Chapa| c.numero = 7)
    })
    .expect("numerar");
    let v = gerar(&p, m, ConteudoDaMarcenaria::Interna { trecho: 0 }, 20.0);
    assert_eq!(numeros(&v), ["1", "2", "3", "4", "7"], "{:?}", baloes(&v));
}

#[test]
fn corte_leva_so_as_cortadas_e_a_peca_atras_do_plano_nao_leva() {
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    let prateleira = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            864.0,
            600.0,
            rot(IDENT, [18.0, 0.0, 400.0]),
        ),
    );
    numerar(
        &mut p,
        m,
        &[
            (Papel::Base, 1),
            (Papel::Tampo, 2),
            (Papel::LateralEsquerda, 3),
            (Papel::LateralDireita, 4),
            (Papel::Porta, 5),
        ],
    );
    p.transacao("numerar", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(prateleira, |c: &mut Chapa| c.numero = 7)
    })
    .expect("numerar");
    let v = gerar(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        },
        20.0,
    );
    // O plano passa no meio do vão: base, tampo, prateleira e porta são cortadas; as laterais não.
    assert_eq!(numeros(&v), ["1", "2", "5", "7"], "{:?}", baloes(&v));
}

#[test]
fn fresta_de_2_mm_entre_portas_nao_da_balao_a_peca_de_tras_na_frontal() {
    // Só as duas portas e um fundo atrás delas: o fundo só aparece na fresta de 2 mm na frontal.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let a = frente(&mut p, m, Papel::Porta, 449.0, 800.0, [0.0, 0.0, 0.0]);
    let b = frente(&mut p, m, Papel::Porta, 449.0, 800.0, [451.0, 0.0, 0.0]);
    let f = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 118.0, 0.0]);
    p.transacao("numerar", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(a, |c: &mut Chapa| c.numero = 5)?;
        tx.alterar(b, |c: &mut Chapa| c.numero = 6)?;
        tx.alterar(f, |c: &mut Chapa| c.numero = 9)
    })
    .expect("numerar");
    let v = externa(&p, m, 20.0);
    let do_fundo: Vec<(f64, f64)> = baloes(&v)
        .into_iter()
        .filter(|(t, _)| t == "9")
        .map(|(_, c)| c)
        .collect();
    // O fundo só ganha balão fora da frontal (na superior, onde ele aparece inteiro): nenhum centro cai
    // na área da frontal (0 a 900 em x, 0 a 800 em z).
    for (x, z) in do_fundo {
        assert!(
            !((0.0..=900.0).contains(&x) && (0.0..=800.0).contains(&z)),
            "{x},{z}"
        );
    }
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::EtiquetaSemLugar)
    );
}

#[test]
fn fundo_de_3_mm_cortado_no_corte_ganha_balao() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let fundo = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 118.0, 0.0]);
    p.transacao("fina", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(fundo, |c: &mut Chapa| {
            c.espessura = modelo::Medida::de_mm(3.0).expect("medida");
            c.numero = 9;
        })
    })
    .expect("fina");
    let v = gerar(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        },
        20.0,
    );
    assert_eq!(numeros(&v), ["9"], "{:?}", baloes(&v));
}

#[test]
fn nenhum_balao_toca_texto_cota_balao_nem_chamada_de_outro() {
    for escala in [10.0, 20.0, 25.0] {
        let (p, m) = caixa_numerada();
        let com = externa(&p, m, escala);
        let sem = gerar_detalhe_de_marcenaria(
            &p,
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista {
                escala,
                ..ParametrosVista::default()
            },
        );
        assert!(
            com.avisos
                .iter()
                .all(|a| a.codigo != CodigoDeAviso::EtiquetaSemLugar)
        );
        let obstaculos = caixas_de_obstaculos(&sem.documento, escala);
        let balas: Vec<(String, [f64; 4])> = baloes(&com)
            .into_iter()
            .map(|(t, c)| {
                let cx = caixa_do_balao(&t, c, escala);
                (t, cx)
            })
            .collect();
        for (t, cx) in &balas {
            for o in &obstaculos {
                assert!(!sobrepoe(cx, o), "1:{escala}: balão {t} toca texto ou cota");
            }
            for (u, outra) in &balas {
                if u != t {
                    assert!(!sobrepoe(cx, outra), "1:{escala}: balão {t} toca balão {u}");
                }
            }
        }
        // Cada chamada começa na borda do próprio balão, então pula a caixa que contém o começo dela.
        for (a, b) in chamadas(&com) {
            for (t, cx) in &balas {
                if !(cx[0] <= a.0 && a.0 <= cx[2] && cx[1] <= a.1 && a.1 <= cx[3]) {
                    assert!(
                        !segmento_corta(a, b, cx),
                        "1:{escala}: chamada corta balão {t}"
                    );
                }
            }
        }
    }
}

#[test]
fn acima_de_400_pecas_visiveis_so_400_baloes_e_um_aviso_com_uma_peca() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let mat = material(&mut p);
    // 401 placas de 200 x 200 mm, de frente, em diagonal: nenhuma sobrepõe outra em nenhuma das três
    // projeções. (A grade lado a lado também cabe no orçamento: ver o teste da grade de 401 abaixo.)
    for i in 0..401u32 {
        let x = f64::from(i) * 300.0;
        let z = f64::from(i) * 300.0;
        let id = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                200.0,
                200.0,
                rot(DE_FRENTE, [x, 0.0, z]),
            ),
        );
        p.transacao("numerar", |tx| {
            tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
            tx.alterar(id, |c: &mut Chapa| c.numero = i + 1)
        })
        .expect("numerar");
    }
    let v = externa(&p, m, 20.0);
    // Uma peça, um balão: 400 balões (o teto), e a 401ª peça fica sem.
    assert_eq!(baloes(&v).len(), 400, "{:?}", v.avisos);
    let avisos: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::LimiteDeTrabalho)
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", v.avisos);
    assert!(
        avisos[0].mensagem.contains("1 peça(s) ficaram sem balão"),
        "{}",
        avisos[0].mensagem
    );
}

/// O projeto com a chapa `chapa` com número 0, como um arquivo antigo a guardou.
fn com_chapa_sem_numero(p: &Projeto, chapa: Id<Chapa>) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    let chapas = json["chapas"].as_object_mut().expect("chapas é um objeto");
    chapas
        .get_mut(&chapa.uuid().to_string())
        .expect("a chapa está no arquivo")["numero"] = serde_json::json!(0);
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

/// Um móvel sem nenhuma chapa, para o teste inserir as peças que quiser.
fn movel_vazio(p: &mut Projeto, amb: Id<Ambiente>) -> Id<Movel> {
    inserir(
        p,
        Movel {
            ambiente: amb,
            nome: "Grade".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    )
}

#[test]
fn o_mesmo_movel_com_outros_ids_da_os_mesmos_centros_e_textos() {
    let (p1, m1) = caixa_numerada();
    let (p2, m2) = caixa_numerada();
    let a = externa(&p1, m1, 20.0);
    let b = externa(&p2, m2, 20.0);
    assert_eq!(
        a.documento,
        externa(&p1, m1, 20.0).documento,
        "duas gerações iguais"
    );
    assert_eq!(numeros(&a), numeros(&b));
    let mut ca: Vec<(String, i64, i64)> = baloes(&a)
        .into_iter()
        .map(|(t, (x, y))| (t, (x * 1e6).round() as i64, (y * 1e6).round() as i64))
        .collect();
    let mut cb: Vec<(String, i64, i64)> = baloes(&b)
        .into_iter()
        .map(|(t, (x, y))| (t, (x * 1e6).round() as i64, (y * 1e6).round() as i64))
        .collect();
    ca.sort();
    cb.sort();
    assert_eq!(ca, cb);
}

#[test]
fn ids_sao_unicos_e_a_origem_do_balao_e_a_chapa_do_mesmo_numero() {
    let (p, m) = caixa_numerada();
    let v = externa(&p, m, 20.0);
    let ids: HashSet<Id<Entidade2D>> = v.documento.modelo.iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), v.documento.modelo.len(), "ids repetidos");
    let textos = baloes(&v);
    assert_eq!(v.origens.len(), textos.len());
    let numero_da_chapa: std::collections::BTreeMap<Uuid, u32> = p
        .chapas_do_movel(m)
        .map(|(id, c)| (id.uuid(), c.numero))
        .collect();
    let mut vistos = BTreeSet::new();
    for (id, uuid) in &v.origens {
        let texto = v
            .documento
            .modelo
            .iter()
            .find(|e| e.id == *id)
            .and_then(|e| match &e.forma {
                Forma2D::Texto(t) => Some(t.valor.clone()),
                _ => None,
            })
            .expect("texto da origem");
        assert_eq!(
            numero_da_chapa.get(uuid).map(|n| n.to_string()),
            Some(texto.clone())
        );
        assert!(vistos.insert(*uuid), "chapa com dois balões");
    }
}

/// O modelo recusa posição com NaN ao inserir, então o NaN não chega à vista. Este teste põe a peça
/// longe (10 km) e confere que a vista sai sem pânico e com o balão dela, como qualquer outra.
#[test]
fn peca_muito_longe_nao_da_panico_e_leva_o_seu_balao() {
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    let longe = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Porta,
            200.0,
            200.0,
            rot(DE_FRENTE, [1.0e7, 0.0, 0.0]),
        ),
    );
    p.transacao("numerar", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(longe, |c: &mut Chapa| c.numero = 42)
    })
    .expect("numerar");
    let v = externa(&p, m, 20.0);
    assert!(numeros(&v).contains(&"42".to_owned()), "{:?}", baloes(&v));
}

#[test]
fn na_prancha_o_balao_sai_e_fica_dentro_da_caixa_do_documento() {
    let (mut p, m) = caixa_numerada();
    let id = vista_nova(
        &mut p,
        "Externa",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Externa,
        },
    );
    let g = gerar_vista(&p, id, Default::default(), &Default::default());
    assert!(matches!(g.estado, EstadoDaVista::Pronta), "{:?}", g.estado);
    let (_, documentos) = gerar_vista_para_saida(&p, id, Default::default());
    let v = externa(&p, m, 20.0);
    assert_eq!(numeros(&v), ["1", "2", "3", "4", "5"]);
    assert!(
        documentos.gerada.modelo.iter().any(|e| matches!(
            &e.forma,
            Forma2D::Texto(t) if t.valor == "5"
        )),
        "o balão 5 não saiu na prancha"
    );
}

#[test]
fn sem_lugar_avisa_uma_vez_com_os_numeros_em_ordem() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let mat = material(&mut p);
    // 30 placas de 30 x 30 mm num grid denso de 6 x 5, a 40 mm: as do meio não acham lugar fora.
    for i in 0..30u32 {
        let (col, lin) = (i % 6, i / 6);
        let x = f64::from(col) * 40.0;
        let z = f64::from(lin) * 40.0;
        let id = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                30.0,
                30.0,
                rot(DE_FRENTE, [x, 0.0, z]),
            ),
        );
        p.transacao("numerar", |tx| {
            tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
            tx.alterar(id, |c: &mut Chapa| c.numero = i + 1)
        })
        .expect("numerar");
    }
    let v = gerar(&p, m, ConteudoDaMarcenaria::Externa, 10.0);
    // Todas as 30 peças têm balão (as sem lugar ficam sobre a peça), e um só aviso lista os números em ordem.
    assert_eq!(baloes(&v).len(), 30);
    let avisos: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", v.avisos);
    let mensagem = &avisos[0].mensagem;
    let prefixo = "Balão sem lugar livre na vista externa, ficou sobre a peça: ";
    assert!(mensagem.starts_with(prefixo), "{mensagem}");
    let lista = mensagem[prefixo.len()..].trim_end_matches('.');
    let numeros: Vec<u32> = lista
        .split(", ")
        .map(|n| n.parse::<u32>().expect("número"))
        .collect();
    assert!(!numeros.is_empty());
    assert!(
        numeros.windows(2).all(|w| w[0] < w[1]),
        "fora de ordem: {numeros:?}"
    );
    assert!(numeros.iter().all(|n| (1..=30).contains(n)));
}

#[test]
fn baloes_apertados_nao_se_tocam_nem_tocam_texto_quando_nao_ha_aviso() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let mat = material(&mut p);
    // 12 placas de 30 x 30 mm num grid de 4 x 3, a 80 mm: os balões de fora ficam perto uns dos outros.
    for i in 0..12u32 {
        let (col, lin) = (i % 4, i / 4);
        let x = f64::from(col) * 120.0;
        let z = f64::from(lin) * 120.0;
        let id = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                30.0,
                30.0,
                rot(DE_FRENTE, [x, 0.0, z]),
            ),
        );
        p.transacao("numerar", |tx| {
            tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
            tx.alterar(id, |c: &mut Chapa| c.numero = i + 1)
        })
        .expect("numerar");
    }
    let esc = 10.0;
    let com = gerar(&p, m, ConteudoDaMarcenaria::Externa, esc);
    assert_eq!(baloes(&com).len(), 12);
    assert!(
        com.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::EtiquetaSemLugar),
        "{:?}",
        com.avisos
    );
    let sem = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::Externa,
        &ParametrosVista {
            escala: esc,
            ..ParametrosVista::default()
        },
    );
    let obstaculos = caixas_de_obstaculos(&sem.documento, esc);
    let balas: Vec<(String, [f64; 4])> = baloes(&com)
        .into_iter()
        .map(|(t, c)| {
            let cx = caixa_do_balao(&t, c, esc);
            (t, cx)
        })
        .collect();
    for (i, (t, cx)) in balas.iter().enumerate() {
        for o in &obstaculos {
            assert!(!sobrepoe(cx, o), "balão {t} toca texto ou cota");
        }
        for (j, (u, outra)) in balas.iter().enumerate() {
            if i != j {
                assert!(!sobrepoe(cx, outra), "balão {t} toca balão {u}");
            }
        }
    }
}

/// Os pontos da âncora: os círculos de 0,4 mm de papel na camada de texto (raio na escala `esc`).
fn pontos_de_ancora(v: &Vista, esc: f64) -> Vec<(f64, f64)> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Circulo(c)
                if e.comuns.camada == camadas::TEXTO && (c.raio - 0.4 * esc).abs() <= TOL =>
            {
                Some((c.centro.x, c.centro.y))
            }
            _ => None,
        })
        .collect()
}

/// O projeto com as chapas `ids` com número 0, como um arquivo antigo as guardou (uma ida e volta).
fn com_chapas_sem_numero(p: &Projeto, ids: &[Id<Chapa>]) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    let chapas = json["chapas"].as_object_mut().expect("chapas é um objeto");
    for id in ids {
        chapas
            .get_mut(&id.uuid().to_string())
            .expect("a chapa está no arquivo")["numero"] = serde_json::json!(0);
    }
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

#[test]
fn balao_sem_chamada_nao_tem_ponto() {
    // Na caixa numerada a porta (5) e o tampo (2) ficam dentro da peça: sem chamada, sem ponto. O
    // ponto só marca a ponta da chamada (base e lateral direita, com chamada).
    let (p, m) = caixa_numerada();
    let esc = 20.0;
    let v = externa(&p, m, esc);
    let pontos = pontos_de_ancora(&v, esc);
    assert_eq!(pontos.len(), chamadas(&v).len(), "{pontos:?}");
    for texto in ["5", "2"] {
        let (x, y) = centro_do(&v, texto);
        assert!(
            pontos
                .iter()
                .all(|(px, py)| (px - x).abs() > TOL || (py - y).abs() > TOL),
            "balão {texto} sem chamada tem ponto em cima"
        );
    }
    // Cada ponto cai na ponta de uma chamada.
    for (px, py) in &pontos {
        assert!(
            chamadas(&v)
                .iter()
                .any(|(_, fim)| (fim.0 - px).abs() <= TOL && (fim.1 - py).abs() <= TOL),
            "ponto ({px}, {py}) sem chamada"
        );
    }
}

#[test]
fn vao_de_3_mm_entre_portas_nao_da_balao_a_peca_de_tras_na_frontal() {
    // Duas portas de 448,5 mm com 3 mm de vão (a folga padrão do motor) e um fundo atrás delas: o
    // fundo só aparece no vão, e a externa não pode dar balão a ele pela frontal.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let a = frente(&mut p, m, Papel::Porta, 448.5, 800.0, [0.0, 0.0, 0.0]);
    let b = frente(&mut p, m, Papel::Porta, 448.5, 800.0, [451.5, 0.0, 0.0]);
    let f = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 118.0, 0.0]);
    p.transacao("numerar", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(a, |c: &mut Chapa| c.numero = 5)?;
        tx.alterar(b, |c: &mut Chapa| c.numero = 6)?;
        tx.alterar(f, |c: &mut Chapa| c.numero = 9)
    })
    .expect("numerar");
    let v = externa(&p, m, 20.0);
    for (x, z) in baloes(&v)
        .into_iter()
        .filter(|(t, _)| t == "9")
        .map(|(_, c)| c)
    {
        assert!(
            !((0.0..=900.0).contains(&x) && (0.0..=800.0).contains(&z)),
            "o fundo ganhou balão na frontal: {x},{z}"
        );
    }
}

#[test]
fn peca_sem_numero_sem_lugar_avisa_com_interrogacao_mesmo_sozinha() {
    // 30 placas de 30 x 30 mm num grid denso (como o aviso de sem lugar), todas com número 0: os balões
    // são todos "?", e o aviso tem de sair e listar "?" mesmo sem nenhum número.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let mat = material(&mut p);
    let mut ids = Vec::new();
    for i in 0..30u32 {
        let (col, lin) = (i % 6, i / 6);
        let id = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                30.0,
                30.0,
                rot(
                    DE_FRENTE,
                    [f64::from(col) * 40.0, 0.0, f64::from(lin) * 40.0],
                ),
            ),
        );
        ids.push(id);
    }
    let p = com_chapas_sem_numero(&p, &ids);
    let v = gerar(&p, m, ConteudoDaMarcenaria::Externa, 10.0);
    let avisos: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", v.avisos);
    let mensagem = &avisos[0].mensagem;
    let lista = mensagem
        .split(": ")
        .nth(1)
        .expect("lista")
        .trim_end_matches('.');
    assert!(
        lista.split(", ").all(|n| n == "?"),
        "só '?' devia sair: {mensagem}"
    );
    assert!(lista.starts_with('?'), "{mensagem}");
}

#[test]
fn grade_de_401_placas_lado_a_lado_da_400_baloes_e_um_aviso_em_menos_de_20_s() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let mat = material(&mut p);
    // 401 placas de 200 x 200 mm encostadas, numa grade de 21 colunas: nenhuma tapa outra (mesma frente).
    for i in 0..401u32 {
        let (col, lin) = (i % 21, i / 21);
        let x = f64::from(col) * 200.0;
        let z = f64::from(lin) * 200.0;
        let id = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                200.0,
                200.0,
                rot(DE_FRENTE, [x, 0.0, z]),
            ),
        );
        p.transacao("numerar", |tx| {
            tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
            tx.alterar(id, |c: &mut Chapa| c.numero = i + 1)
        })
        .expect("numerar");
    }
    let inicio = std::time::Instant::now();
    let v = externa(&p, m, 20.0);
    let tempo = inicio.elapsed();
    assert!(tempo.as_secs_f64() < 20.0, "a vista levou {tempo:?}");
    assert_eq!(baloes(&v).len(), 400, "{:?}", v.avisos);
    let avisos: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::LimiteDeTrabalho)
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", v.avisos);
    assert!(
        avisos[0].mensagem.contains("1 peça(s) ficaram sem balão"),
        "{}",
        avisos[0].mensagem
    );
}

#[test]
fn na_prancha_a_caixa_do_documento_contem_o_contorno_inteiro_de_cada_balao() {
    let (mut p, m) = caixa_numerada();
    let id = vista_nova(
        &mut p,
        "Externa",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Externa,
        },
    );
    let (_, documentos) = gerar_vista_para_saida(&p, id, Default::default());
    let caixa =
        cad2d::caderno::caixa_do_documento(&documentos.gerada).expect("a prancha tem caixa");
    let na_caixa = |x: f64, y: f64| {
        caixa[0] - TOL <= x && x <= caixa[2] + TOL && caixa[1] - TOL <= y && y <= caixa[3] + TOL
    };
    let mut contornos = 0;
    for e in &documentos.gerada.modelo {
        if e.comuns.camada != camadas::TEXTO {
            continue;
        }
        match &e.forma {
            Forma2D::Circulo(c) if c.raio > 0.5 * 20.0 => {
                contornos += 1;
                for (x, y) in [
                    (c.centro.x - c.raio, c.centro.y),
                    (c.centro.x + c.raio, c.centro.y),
                    (c.centro.x, c.centro.y - c.raio),
                    (c.centro.x, c.centro.y + c.raio),
                ] {
                    assert!(na_caixa(x, y), "contorno do balão fora da caixa: {x}, {y}");
                }
            }
            Forma2D::Polilinha(pl) if pl.fechada => {
                contornos += 1;
                for vt in &pl.vertices {
                    assert!(
                        na_caixa(vt.x, vt.y),
                        "cápsula fora da caixa: {}, {}",
                        vt.x,
                        vt.y
                    );
                }
            }
            _ => {}
        }
    }
    assert!(contornos >= 5, "{contornos} contornos na prancha");
}

/// Com os balões desligados, a interna e o corte saem como o desenho de base: os balões só acrescentam
/// entidades de id novo, e as outras saem na mesma ordem.
fn checar_sem_baloes(p: &Projeto, m: Id<Movel>, conteudo: impl Fn() -> ConteudoDaMarcenaria) {
    let sem = gerar_detalhe_de_marcenaria(
        p,
        m,
        conteudo(),
        &ParametrosVista {
            escala: 20.0,
            ..ParametrosVista::default()
        },
    );
    assert!(baloes(&sem).is_empty());
    assert!(sem.origens.is_empty());
    let com = gerar(p, m, conteudo(), 20.0);
    assert!(!baloes(&com).is_empty());
    let ids_sem: HashSet<Id<Entidade2D>> = sem.documento.modelo.iter().map(|e| e.id).collect();
    let mantidas: Vec<&Entidade2D> = com
        .documento
        .modelo
        .iter()
        .filter(|e| ids_sem.contains(&e.id))
        .collect();
    let so_sem: Vec<&Entidade2D> = sem.documento.modelo.iter().collect();
    assert_eq!(mantidas.len(), so_sem.len());
    for (a, b) in mantidas.iter().zip(&so_sem) {
        assert_eq!(a, b);
    }
}

#[test]
fn interna_e_corte_com_baloes_desligados_saem_como_o_desenho_de_base() {
    let (p, m) = caixa_numerada();
    checar_sem_baloes(&p, m, || ConteudoDaMarcenaria::Interna { trecho: 0 });
    checar_sem_baloes(&p, m, || ConteudoDaMarcenaria::Corte {
        trecho: 0,
        posicao: None,
    });
}

#[test]
fn corte_da_balao_a_chapa_de_2_5_e_de_2_mm_em_posicao_nao_redonda() {
    // Chapas finas (2,5 e 2,0 mm) cortadas pelo plano: nada tapa a seção, e a folga no corte é de 0,2 mm.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let a = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 117.3, 0.0]);
    let b = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 301.7, 0.0]);
    p.transacao("finas", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(a, |c: &mut Chapa| {
            c.espessura = modelo::Medida::de_mm(2.5).expect("medida");
            c.numero = 9;
        })?;
        tx.alterar(b, |c: &mut Chapa| {
            c.espessura = modelo::Medida::de_mm(2.0).expect("medida");
            c.numero = 10;
        })
    })
    .expect("finas");
    let v = gerar(
        &p,
        m,
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        },
        20.0,
    );
    let nums = numeros(&v);
    assert!(nums.contains(&"9".to_string()), "{:?}", baloes(&v));
    assert!(nums.contains(&"10".to_string()), "{:?}", baloes(&v));
}

#[test]
fn fundo_de_3_mm_ganha_balao_na_externa() {
    // O fundo de 3 mm aparece inteiro de cima (uma faixa de 3 mm): a folga de 1,25 mm contra a própria
    // silhueta ainda deixa o centro da faixa valendo.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let fundo = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 118.0, 0.0]);
    p.transacao("fino", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(fundo, |c: &mut Chapa| {
            c.espessura = modelo::Medida::de_mm(3.0).expect("medida");
            c.numero = 9;
        })
    })
    .expect("fino");
    let v = externa(&p, m, 20.0);
    assert!(numeros(&v).contains(&"9".to_string()), "{:?}", baloes(&v));
}

#[test]
fn fundo_de_3_mm_so_de_cima_ganha_balao_no_superior_com_porta_e_lateral_tapando() {
    // Porta cobre a frontal e a lateral cobre a lateral: o fundo só aparece de cima, numa faixa de 3 mm. A
    // folga da silhueta (1,25 mm, uma de cada lado) deixa o centro da faixa valendo. Com 2,5 mm, não cabe.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_vazio(&mut p, amb);
    let mat = material(&mut p);
    let fundo = frente(&mut p, m, Papel::Fundo, 900.0, 800.0, [0.0, 118.0, 0.0]);
    let porta = frente(&mut p, m, Papel::Porta, 900.0, 800.0, [0.0, 0.0, 0.0]);
    let lateral = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::LateralEsquerda,
            800.0,
            600.0,
            rot(DE_LADO, [0.0, 0.0, 0.0]),
        ),
    );
    p.transacao("fundo_porta_lateral", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.proximo_numero_peca = 1000)?;
        tx.alterar(fundo, |c: &mut Chapa| {
            c.espessura = modelo::Medida::de_mm(3.0).expect("medida");
            c.numero = 9;
        })?;
        tx.alterar(porta, |c: &mut Chapa| c.numero = 5)?;
        tx.alterar(lateral, |c: &mut Chapa| c.numero = 3)
    })
    .expect("fundo, porta e lateral");
    let v = externa(&p, m, 20.0);
    assert!(numeros(&v).contains(&"9".to_string()), "{:?}", baloes(&v));
    // O balão do fundo sai com chamada até a faixa dele no quadro superior: x entre a frontal e a lateral e y
    // abaixo da frontal (negativo). A frontal tem y de 0 a 800 e o lateral começa em x de 900.
    let c = centro_do(&v, "9");
    let (_, fim) = chamada_que_sai_do_balao(&v, c).expect("o fundo sai com chamada");
    assert!(
        (0.0..=900.0).contains(&fim.0) && fim.1 < 0.0,
        "âncora do fundo: {fim:?}"
    );
}
