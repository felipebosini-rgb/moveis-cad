//! A geometria dos vãos como o motor a calcula (PR B do editor de móvel): o mesmo cálculo que
//! posiciona as divisórias, as prateleiras e as frentes, para a elevação mostrar o vão.

mod comum;

use chapas::geometria::caixa_envolvente;
use chapas::{GeometriaDoVao, geometria_dos_vaos};
use comum::*;
use modelo::*;

fn vao_de(vaos: &[GeometriaDoVao], no: u32) -> &GeometriaDoVao {
    vaos.iter()
        .find(|v| v.no == no)
        .unwrap_or_else(|| panic!("sem o vão {no}: {vaos:?}"))
}

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

fn livre(no: u32) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(vec![]),
    }
}

fn dividido(no: u32, sentido: Sentido, partes: Vec<(Tamanho, Vao)>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Dividido {
            sentido,
            partes: partes.into_iter().map(|(t, v)| Parte::nova(t, v)).collect(),
        },
    }
}

/// O mesmo balcão do exemplo da especificação (1200, divisória vertical com a parte da
/// esquerda fixa em 400): as bordas dos vãos são as faces das chapas que os fecham.
#[test]
fn os_vaos_batem_com_as_faces_das_chapas() {
    let r = exemplo_especificacao();
    let vaos = geometria_dos_vaos(&r, &catalogo()).unwrap();
    assert_eq!(vaos.len(), 3, "{vaos:?}");
    let g = gerar_simples(&r, &[]);
    let caixa = |p: Papel| caixa_envolvente(chapa(&g, p, 0)).unwrap();
    let divisoria = caixa(Papel::Divisoria);
    let base = caixa(Papel::Base);
    let lateral_esq = caixa(Papel::LateralEsquerda);
    let lateral_dir = caixa(Papel::LateralDireita);
    let travessa = caixa(Papel::TravessaFrontal);

    let raiz = vao_de(&vaos, 0);
    assert!(!raiz.livre, "a raiz está dividida");
    assert_eq!(raiz.x, (lateral_esq.max[0], lateral_dir.min[0]));
    assert_eq!(raiz.z, (base.max[2], travessa.min[2]));

    let esq = vao_de(&vaos, 1);
    assert!(esq.livre);
    assert_eq!(esq.trecho, 0);
    assert_eq!(esq.x, (lateral_esq.max[0], divisoria.min[0]));
    assert_eq!(esq.z, raiz.z);
    assert_eq!(esq.x.1 - esq.x.0, mm(400.0), "a parte fixa de 400");

    let dir = vao_de(&vaos, 2);
    assert!(dir.livre);
    assert_eq!(dir.x, (divisoria.max[0], lateral_dir.min[0]));
    // A espessura é a da chapa da caixa (a da divisória e a das prateleiras).
    assert_eq!(esq.espessura, divisoria.max[0] - divisoria.min[0]);
    assert_eq!(dir.espessura, esq.espessura);
}

/// Em ordem de trecho e de número de nó, qualquer que seja a ordem em que o motor os achou.
#[test]
fn a_ordem_e_a_de_trecho_e_de_no() {
    let mut r = exemplo_especificacao();
    // Números fora de ordem na árvore: a de baixo tem o nó menor.
    r.trechos[0].interior = dividido(
        9,
        Sentido::Horizontal,
        vec![
            (Tamanho::Proporcao(1), livre(7)),
            (Tamanho::Proporcao(1), livre(3)),
        ],
    );
    r.trechos[0].frentes.clear();
    let nos: Vec<u32> = geometria_dos_vaos(&r, &catalogo())
        .unwrap()
        .iter()
        .map(|v| v.no)
        .collect();
    assert_eq!(nos, vec![3, 7, 9]);
}

/// Divisão horizontal: a primeira parte é a de cima; as duas partes e a divisória somam o vão
/// (a divisória é a espessura da chapa da caixa).
#[test]
fn divisao_horizontal_a_de_baixo_fixa() {
    let mut r = balcao();
    r.trechos[0].interior = dividido(
        0,
        Sentido::Horizontal,
        vec![
            (Tamanho::Proporcao(1), livre(1)),
            (Tamanho::Fixo(mm(300.0)), livre(2)),
        ],
    );
    r.trechos[0].frentes.clear();
    r.proximo_no = 3;
    let vaos = geometria_dos_vaos(&r, &catalogo()).unwrap();
    let (raiz, cima, baixo) = (vao_de(&vaos, 0), vao_de(&vaos, 1), vao_de(&vaos, 2));
    let e = raiz.espessura;
    assert_eq!(baixo.z, (raiz.z.0, raiz.z.0 + mm(300.0)));
    assert_eq!(cima.z, (baixo.z.1 + e, raiz.z.1));
    assert_eq!(cima.x, raiz.x);
    assert_eq!(baixo.x, raiz.x);
    let g = gerar_simples(&r, &[]);
    let div = caixa_envolvente(chapa(&g, Papel::Divisoria, 0)).unwrap();
    assert_eq!((div.min[2], div.max[2]), (baixo.z.1, cima.z.0));
}

/// O trecho B é deslocado em X pela largura do A, como as chapas dele; cada um tem a espessura
/// da própria caixa e o número do trecho.
#[test]
fn o_trecho_b_vem_na_origem_do_proprio_trecho() {
    let mut r = balcao();
    let mut b = balcao().trechos.remove(0);
    b.caixa.largura = mm(600.0);
    b.interior = dividido(
        10,
        Sentido::Vertical,
        vec![
            (Tamanho::Fixo(mm(200.0)), livre(11)),
            (Tamanho::Proporcao(1), livre(12)),
        ],
    );
    b.frentes.clear();
    r.trechos[0].frentes.clear();
    r.trechos.push(b);
    r.cantos.push(modelo::Canto {
        virada: modelo::Lado::Direita,
        passa: modelo::Passa::Primeiro,
        tipo: modelo::TipoDeCanto::Cego,
        regua: modelo::Medida::ZERO,
    });
    r.proximo_no = 13;
    let vaos = geometria_dos_vaos(&r, &catalogo()).unwrap();
    let a = vao_de(&vaos, 0);
    assert_eq!(a.trecho, 0);
    assert!(a.livre);
    let raiz_b = vao_de(&vaos, 10);
    assert_eq!(raiz_b.trecho, 1);
    assert!(!raiz_b.livre);
    let esq = vao_de(&vaos, 11);
    assert_eq!(esq.trecho, 1);
    assert_eq!(esq.x.1 - esq.x.0, mm(200.0));
    // Os vãos saem no sistema do próprio trecho (o canto é que os posiciona): o B começa na
    // origem dele, com a face de dentro da lateral esquerda a 15 mm.
    let g = gerar_simples(&r, &[]);
    let lateral_b = g
        .chapas
        .iter()
        .find(|c| {
            c.chapa.papel == Papel::LateralEsquerda
                && c.chapa.chave().is_some_and(|k| k.trecho == 1)
        })
        .expect("lateral do B");
    // A lateral também no sistema reto do B (o vão está nele): a transformação do trecho sai.
    let mut lateral_reta = lateral_b.chapa.clone();
    lateral_reta.posicao = r
        .transformacao_do_trecho(1)
        .inversa()
        .compor(&lateral_reta.posicao);
    let lateral_b = caixa_envolvente(&lateral_reta).unwrap();
    assert_eq!(raiz_b.x.0, lateral_b.max[0]);
    assert_eq!(esq.x.0, raiz_b.x.0);
}

/// O vão com itens é um vão livre também (folha da árvore); o dividido, não.
#[test]
fn vao_com_itens_e_livre() {
    let r = balcao();
    let vaos = geometria_dos_vaos(&r, &catalogo()).unwrap();
    assert_eq!(vaos.len(), 1);
    assert!(vaos[0].livre, "o balcão de fábrica tem prateleiras no vão");
}

/// A divisão que não cabe não tem as partes: o motor relata a pendência em `gerar`, e a
/// geometria não inventa vãos.
#[test]
fn divisao_que_nao_cabe_nao_tem_partes() {
    let mut r = balcao();
    r.trechos[0].interior = dividido(
        0,
        Sentido::Vertical,
        vec![
            (Tamanho::Fixo(mm(5000.0)), livre(1)),
            (Tamanho::Proporcao(1), livre(2)),
        ],
    );
    r.trechos[0].frentes.clear();
    r.proximo_no = 3;
    let vaos = geometria_dos_vaos(&r, &catalogo()).unwrap();
    let nos: Vec<u32> = vaos.iter().map(|v| v.no).collect();
    assert_eq!(nos, vec![0], "só a raiz: {vaos:?}");
    assert!(!vaos[0].livre);
}
