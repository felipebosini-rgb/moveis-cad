//! Detalhamento de marcenaria, M1b: a externa do móvel (frontal, superior e lateral esquerda) com
//! as linhas que ficam visíveis (a peça à frente tapa a de trás, a peça inclinada não tapa e avisa),
//! o título com o número do móvel, as 5 cotas gerais (com casas por cadeia), a bancada, o fundo no
//! rasgo e a religação das cotas (chapa e casas). Cada teste confere uma regra com uma conta feita
//! à mão.

mod comum_vistas;

use std::collections::BTreeSet;

use cad2d::cotas::texto_da_cota;
use cad2d::vistas::camadas;
use cad2d::vistas::{
    AvisoDaVista, CodigoDeAviso, ParametrosVista, ProjecaoDaVista, Vista,
    gerar_detalhe_de_marcenaria, gerar_detalhe_do_movel, religar_cotas,
};
use comum_vistas::*;
use modelo::{
    Ambiente, BancadaVisual, Chapa, ConteudoDaMarcenaria, Cota, Documento2D, Entidade2D, Forma2D,
    Id, IdQualquer, LigacaoObjeto, Movel, NomeTabela, OrigemUsinagem, Papel, Ponto2, Projeto,
    ReferenciaObjeto, Texto, TipoCota, Transformacao, Usinagem, VariavelCota, Vetor3D,
};

/// Tolerância para comparar coordenadas de desenho (mm).
const TOL: f64 = 1e-6;

const IDENT: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A porta do helper `movel`: comprimento em X, largura em Z, espessura em -Y.
const PORTA: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];

/// Lateral do helper `movel`: comprimento em Z, largura em Y, espessura em X.
const LATERAL: [[f64; 3]; 3] = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];

/// Um segmento do desenho, em mm.
type Seg = ((f64, f64), (f64, f64));

fn movel_nu(p: &mut Projeto, amb: Id<Ambiente>, nome: &str) -> Id<Movel> {
    inserir(
        p,
        Movel {
            ambiente: amb,
            nome: nome.into(),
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

/// O móvel de 900 x 600 x 800 do helper `movel`, sem a porta: base, tampo e duas laterais.
fn caixa_sem_porta() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    let pecas = [
        chapa(
            m,
            mat,
            Papel::Base,
            900.0,
            600.0,
            rot(IDENT, [0.0, 0.0, 0.0]),
        ),
        chapa(
            m,
            mat,
            Papel::Tampo,
            900.0,
            600.0,
            rot(IDENT, [0.0, 0.0, 782.0]),
        ),
        chapa(
            m,
            mat,
            Papel::LateralEsquerda,
            800.0,
            600.0,
            rot(LATERAL, [18.0, 0.0, 0.0]),
        ),
        chapa(
            m,
            mat,
            Papel::LateralDireita,
            800.0,
            600.0,
            rot(LATERAL, [900.0, 0.0, 0.0]),
        ),
    ];
    for c in pecas {
        inserir(&mut p, c);
    }
    (p, m)
}

/// O móvel do helper `movel` (com a porta na frente), de 900 x 600 x 800.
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

/// Só a base de `largura` x 600 x 18, deitada na origem, num móvel sem receita.
fn base_de(largura: f64) -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Base,
            largura,
            600.0,
            rot(IDENT, [0.0, 0.0, 0.0]),
        ),
    );
    (p, m)
}

/// Uma porta de `largura` mm (no X, a partir de `x0`), de 800 mm de altura, com `y0` dado: a
/// espessura vai de `y0 - 18` a `y0` (`y0 = -18` é a frente, `y0 = 0` fica atrás dela).
fn painel(p: &mut Projeto, m: Id<Movel>, papel: Papel, largura: f64, x0: f64, y0: f64) {
    let mat = material(p);
    inserir(
        p,
        chapa(m, mat, papel, largura, 800.0, rot(PORTA, [x0, y0, 0.0])),
    );
}

/// A porta do móvel (papel `Porta`), como `painel`.
fn porta(p: &mut Projeto, m: Id<Movel>, x0: f64, largura: f64, y0: f64) {
    painel(p, m, Papel::Porta, largura, x0, y0);
}

fn externa(p: &Projeto, m: Id<Movel>) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::Externa,
        &ParametrosVista::default(),
    )
}

/// Os segmentos de uma camada: linhas e os lados das polilinhas.
fn segmentos(v: &Vista, camada: &str) -> Vec<Seg> {
    let mut saida = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camada {
            continue;
        }
        match &e.forma {
            Forma2D::Linha(l) => saida.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
                for w in pts.windows(2) {
                    saida.push((w[0], w[1]));
                }
                if pl.fechada && pts.len() >= 2 {
                    saida.push((pts[pts.len() - 1], pts[0]));
                }
            }
            _ => {}
        }
    }
    saida
}

/// Os lados de um retângulo `(x0, y0, x1, y1)`: os 4 segmentos, cada um na sua ordem.
fn lados_do_retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Seg> {
    vec![
        ((x0, y0), (x1, y0)),
        ((x1, y0), (x1, y1)),
        ((x1, y1), (x0, y1)),
        ((x0, y1), (x0, y0)),
    ]
}

/// Os segmentos com as duas pontas dentro do quadro da frontal (`[0, w] x [0, h]`).
fn da_frontal(segs: &[Seg], w: f64, h: f64) -> Vec<Seg> {
    let dentro =
        |(x, y): (f64, f64)| (-TOL..=w + TOL).contains(&x) && (-TOL..=h + TOL).contains(&y);
    segs.iter()
        .copied()
        .filter(|(a, b)| dentro(*a) && dentro(*b))
        .collect()
}

/// Os segmentos da superior: as duas pontas abaixo do eixo do quadro (v < 0).
fn superior(segs: &[Seg]) -> Vec<Seg> {
    segs.iter()
        .copied()
        .filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0)
        .collect()
}

/// Os segmentos exatos (em µm, ponta menor primeiro), ordenados: a comparação é de conjuntos
/// com repetição.
fn em_micrometros(segs: &[Seg]) -> Vec<[i64; 4]> {
    let um = |v: f64| (v * 1000.0).round() as i64;
    let mut saida: Vec<[i64; 4]> = segs
        .iter()
        .map(|&(a, b)| {
            let ka = [um(a.0), um(a.1)];
            let kb = [um(b.0), um(b.1)];
            if ka <= kb {
                [ka[0], ka[1], kb[0], kb[1]]
            } else {
                [kb[0], kb[1], ka[0], ka[1]]
            }
        })
        .collect();
    saida.sort();
    saida
}

/// Se o segmento `a`-`b` está em `segs` (nos dois sentidos), com tolerância de 0,001 mm.
fn tem_lado(segs: &[Seg], a: (f64, f64), b: (f64, f64)) -> bool {
    let perto =
        |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() <= 0.001 && (p.1 - q.1).abs() <= 0.001;
    segs.iter()
        .any(|&(x, y)| (perto(x, a) && perto(y, b)) || (perto(x, b) && perto(y, a)))
}

/// Os lados das polilinhas da camada (sem as linhas soltas).
fn lados_das_polilinhas(v: &Vista, camada: &str) -> Vec<Seg> {
    let mut saida = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camada {
            continue;
        }
        if let Forma2D::Polilinha(pl) = &e.forma {
            let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
            for w in pts.windows(2) {
                saida.push((w[0], w[1]));
            }
            if pl.fechada && pts.len() >= 2 {
                saida.push((pts[pts.len() - 1], pts[0]));
            }
        }
    }
    saida
}

fn cotas(v: &Vista) -> Vec<&Cota> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e: &Entidade2D| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// A primeira cota do documento: a de largura da frontal, na externa e no detalhe.
fn primeira_cota(d: &Documento2D) -> &Cota {
    d.modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("uma cota")
}

/// A mesma cota de `primeira_cota`, para mexer nela.
fn primeira_cota_mut(d: &mut Documento2D) -> &mut Cota {
    d.modelo
        .iter_mut()
        .find_map(|e| match &mut e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("uma cota")
}

/// O ajuste 271 (casas) da cota, se ela tem.
fn casas_da_cota(c: &Cota) -> Option<String> {
    c.ajustes
        .iter()
        .find(|v| v.codigo == 271)
        .map(|v| v.valor.clone())
}

/// A cota horizontal de comprimento `mm` (a de largura da frontal, por exemplo).
fn cota_de_comprimento(v: &Vista, mm: f64) -> &Cota {
    cotas(v)
        .into_iter()
        .find(|c| {
            let dx = c.ponto14.x - c.ponto13.x;
            let dy = c.ponto14.y - c.ponto13.y;
            c.rotacao == 0.0 && (dx.abs() - mm).abs() <= TOL && dy.abs() <= TOL
        })
        .unwrap_or_else(|| panic!("nenhuma cota de {mm} mm"))
}

fn textos(v: &Vista) -> Vec<String> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// O texto de valor `valor` do desenho (o primeiro que bate).
fn texto_de(v: &Vista, valor: &str) -> Texto {
    v.documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Texto(t) if t.valor == valor => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("texto {valor:?}"))
}

fn codigos(v: &Vista) -> Vec<CodigoDeAviso> {
    v.avisos.iter().map(|a| a.codigo).collect()
}

/// Uma cota linear com a ponta 0 ligada ao canto `canto` (x_max, y_max, z_max) da chapa, na vista
/// `vista`, e a ponta 0 em `ponto13`.
fn cota_ligada(chapa: Id<Chapa>, canto: [bool; 3], vista: u8, ponto13: (f64, f64)) -> Cota {
    let mut c = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(ponto13.0, ponto13.1, 0.0),
        ponto14: Vetor3D::novo(ponto13.0 + 100.0, ponto13.1, 0.0),
        ..Cota::default()
    };
    c.ligacoes[0].objeto = Some(LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Chapas,
            id: chapa.uuid(),
        },
        referencia: ReferenciaObjeto::Chapa {
            x_max: canto[0],
            y_max: canto[1],
            z_max: canto[2],
        },
        vista,
    });
    c
}

fn documento_com(c: Cota) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    d
}

/// A primeira chapa do móvel com o papel dado.
fn chapas_de_papel(p: &Projeto, m: Id<Movel>, papel: Papel) -> Id<Chapa> {
    p.chapas_do_movel(m)
        .find(|(_, c)| c.papel == papel)
        .map(|(id, _)| id)
        .expect("chapa do papel")
}

/// A projeção da externa do móvel, para religar as cotas dela.
fn projecao_externa(m: Id<Movel>) -> ProjecaoDaVista {
    ProjecaoDaVista::DetalheDeMarcenaria {
        movel: m,
        conteudo: ConteudoDaMarcenaria::Externa,
    }
}

/// Põe o comprimento da base do móvel (mm) por transação.
fn alargar_base(p: &mut Projeto, base: Id<Chapa>, comprimento: f64) {
    p.transacao("alargar", |tx| {
        tx.alterar(base, |c: &mut Chapa| {
            c.comprimento = mm(comprimento);
        })
    })
    .expect("alargar");
}

/// O chanfro da base de 900 x 600: a parte sem o triângulo (600, 0), (900, 0), (900, 300).
fn recorte_do_chanfro() -> Usinagem {
    Usinagem::Recorte {
        contorno: [(600.0, 0.0), (900.0, 0.0), (900.0, 300.0)]
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

#[test]
fn frontal_com_porta_so_mostra_o_retangulo_da_porta() {
    // A porta cobre o móvel inteiro na frente: o que está atrás (base, tampo, laterais) some, e
    // sobram exatamente os 4 lados da porta.
    let (p, m) = caixa_com_porta();
    let v = externa(&p, m);
    let chapas = da_frontal(&segmentos(&v, camadas::CHAPA), 900.0, 800.0);
    assert_eq!(
        em_micrometros(&chapas),
        em_micrometros(&lados_do_retangulo(0.0, 0.0, 900.0, 800.0))
    );
    assert!(!codigos(&v).contains(&CodigoDeAviso::LinhaNaoOcultada));
}

#[test]
fn frontal_sem_porta_mostra_o_interior() {
    // Sem a porta, sobram os 16 lados de base, tampo e das duas laterais, cada um como retângulo
    // da frontal: a base (z de 0 a 18), o tampo (782 a 800), a lateral esquerda e a direita.
    let (p, m) = caixa_sem_porta();
    let v = externa(&p, m);
    let chapas = da_frontal(&segmentos(&v, camadas::CHAPA), 900.0, 800.0);
    let mut esperadas = Vec::new();
    for r in [
        (0.0, 0.0, 900.0, 18.0),
        (0.0, 782.0, 900.0, 800.0),
        (0.0, 0.0, 18.0, 800.0),
        (882.0, 0.0, 900.0, 800.0),
    ] {
        esperadas.extend(lados_do_retangulo(r.0, r.1, r.2, r.3));
    }
    assert_eq!(em_micrometros(&chapas), em_micrometros(&esperadas));
}

#[test]
fn fundo_no_rasgo_nao_risca_a_lateral_a_base_nem_o_tampo() {
    // O fundo (880 x 780 x 7) encaixado atrás, no rasgo: fica dentro da caixa e atrás de base,
    // tampo e laterais. Nenhuma linha dele aparece, e as linhas de chapa não mudam.
    let (mut p, m) = caixa_sem_porta();
    let sem_fundo = segmentos(&externa(&p, m), camadas::CHAPA);
    let mat = material(&mut p);
    let mut fundo = chapa(
        m,
        mat,
        Papel::Fundo,
        880.0,
        780.0,
        rot(PORTA, [10.0, 587.0, 10.0]),
    );
    fundo.espessura = mm(7.0);
    inserir(&mut p, fundo);
    let com_fundo = segmentos(&externa(&p, m), camadas::CHAPA);
    assert_eq!(em_micrometros(&com_fundo), em_micrometros(&sem_fundo));
}

#[test]
fn portas_de_correr_a_da_frente_tapa_a_de_tras_so_no_que_cobre() {
    // A da frente (y de -36 a -18, x de 0 a 460) e a de trás (y de -18 a 0, x de 440 a 900). A de
    // trás aparece só do lado de fora da da frente: de 460 a 900. Nada em x = 440.
    let (mut p, m) = caixa_sem_porta();
    painel(&mut p, m, Papel::PortaCorrer, 460.0, 0.0, -18.0);
    painel(&mut p, m, Papel::PortaCorrer, 460.0, 440.0, 0.0);
    let v = externa(&p, m);
    let chapas = da_frontal(&segmentos(&v, camadas::CHAPA), 900.0, 800.0);
    let mut esperadas = lados_do_retangulo(0.0, 0.0, 460.0, 800.0);
    esperadas.push(((460.0, 0.0), (900.0, 0.0)));
    esperadas.push(((460.0, 800.0), (900.0, 800.0)));
    esperadas.push(((900.0, 0.0), (900.0, 800.0)));
    assert_eq!(em_micrometros(&chapas), em_micrometros(&esperadas));
    assert!(
        chapas
            .iter()
            .all(|(a, b)| (a.0 - 440.0).abs() > TOL && (b.0 - 440.0).abs() > TOL),
        "linha em x = 440: {chapas:?}"
    );
}

#[test]
fn porta_a_45_graus_nao_tapa_e_avisa() {
    // A porta gira 45° em torno do X: não é paralela à vista, então não tapa, e a base atrás
    // continua inteira. Uma peça com peça atrás com caixa sobreposta gera um aviso.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let inclinada = [[1.0, 0.0, 0.0], [0.0, s, -s], [0.0, s, s]];
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Porta,
            900.0,
            800.0,
            rot(inclinada, [0.0, 0.0, 0.0]),
        ),
    );
    let v = externa(&p, m);
    let avisos: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::LinhaNaoOcultada)
        .collect();
    assert_eq!(avisos.len(), 1, "um aviso por vista: {:?}", v.avisos);
    assert!(
        avisos[0].mensagem.starts_with("1 peça(s) inclinada(s)"),
        "{}",
        avisos[0].mensagem
    );
    let chapas = da_frontal(&segmentos(&v, camadas::CHAPA), 900.0, 800.0);
    let topo_da_base = chapas.iter().any(|(a, b)| {
        (a.1 - 18.0).abs() <= TOL && (b.1 - 18.0).abs() <= TOL && a.0.max(b.0) >= 900.0 - TOL
    });
    assert!(
        topo_da_base,
        "a base atrás da porta inclinada continua visível"
    );
}

#[test]
fn porta_girada_45_graus_em_z_aparece_na_superior_com_aviso() {
    // Painel de 400 x 700 girado 45° em Z, em (0, -400, 50): a superior dele é um retângulo
    // inclinado, com os 4 lados entre estes cantos (tolerância 0,001 mm). Peça inclinada: aviso.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let girada = [[s, 0.0, s], [s, 0.0, -s], [0.0, 1.0, 0.0]];
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Porta,
            400.0,
            700.0,
            rot(girada, [0.0, -400.0, 50.0]),
        ),
    );
    let v = externa(&p, m);
    let sup = superior(&segmentos(&v, camadas::CHAPA));
    let cantos = [
        (0.0, -1600.0),
        (282.843, -1317.157),
        (295.571, -1329.885),
        (12.728, -1612.728),
    ];
    for k in 0..4 {
        let (a, b) = (cantos[k], cantos[(k + 1) % 4]);
        assert!(tem_lado(&sup, a, b), "falta o lado {a:?}-{b:?}: {sup:?}");
    }
    assert!(codigos(&v).contains(&CodigoDeAviso::LinhaNaoOcultada));
}

#[test]
fn base_com_chanfro_sozinha_tem_cinco_lados_na_superior() {
    // A base de 900 x 600 com o chanfro (600, 0)-(900, 0)-(900, 300), sozinha no móvel: a superior
    // tem exatamente o contorno dela, cinco lados.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Chanfro");
    let mut base = chapa(
        m,
        mat,
        Papel::Base,
        900.0,
        600.0,
        rot(IDENT, [0.0, 0.0, 0.0]),
    );
    base.usinagens.push(recorte_do_chanfro());
    inserir(&mut p, base);
    let v = externa(&p, m);
    let sup = superior(&segmentos(&v, camadas::CHAPA));
    let esperadas = vec![
        ((0.0, -1200.0), (600.0, -1200.0)),
        ((600.0, -1200.0), (900.0, -900.0)),
        ((900.0, -900.0), (900.0, -600.0)),
        ((900.0, -600.0), (0.0, -600.0)),
        ((0.0, -1200.0), (0.0, -600.0)),
    ];
    assert_eq!(em_micrometros(&sup), em_micrometros(&esperadas));
}

#[test]
fn peca_encostada_na_mesma_profundidade_nao_tapa() {
    // Duas portas lado a lado, na mesma profundidade: nenhuma tapa a outra, e a linha do encontro
    // (x = 450) sai nas duas.
    let (mut p, m) = caixa_sem_porta();
    porta(&mut p, m, 0.0, 450.0, 0.0);
    porta(&mut p, m, 450.0, 450.0, 0.0);
    let v = externa(&p, m);
    let encontro = da_frontal(&segmentos(&v, camadas::CHAPA), 900.0, 800.0)
        .into_iter()
        .filter(|(a, b)| (a.0 - 450.0).abs() <= TOL && (b.0 - 450.0).abs() <= TOL)
        .count();
    assert!(encontro >= 2, "as duas bordas do encontro saem: {encontro}");
    assert!(!codigos(&v).contains(&CodigoDeAviso::LinhaNaoOcultada));
}

#[test]
fn prateleira_com_recorte_de_canto_sai_em_l_na_superior() {
    // Uma prateleira de 400 x 300 com um recorte de 100 x 100 no canto de maior X e de maior Y:
    // na superior ela é um L. Nenhuma linha passa pelo vazio do recorte.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Prateleira");
    let mut prateleira = chapa(
        m,
        mat,
        Papel::PrateleiraFixa,
        400.0,
        300.0,
        rot(IDENT, [0.0, 0.0, 400.0]),
    );
    let ponto = |x: f64, y: f64| {
        Ponto2::novo(
            modelo::Medida::de_mm(x).unwrap(),
            modelo::Medida::de_mm(y).unwrap(),
        )
    };
    prateleira.usinagens.push(Usinagem::Recorte {
        contorno: vec![
            ponto(300.0, 200.0),
            ponto(400.0, 200.0),
            ponto(400.0, 300.0),
            ponto(300.0, 300.0),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    });
    inserir(&mut p, prateleira);
    let v = externa(&p, m);
    // Superior: h = x, v = y - folga - d. A folga é 12 mm vezes a escala (50 por padrão: 600 mm), e
    // a profundidade da caixa é 300.
    let folga = 12.0 * ParametrosVista::default().escala_valida();
    let v0 = -folga - 300.0;
    let no_recorte = |(x, y): (f64, f64)| {
        x > 300.0 + 1.0 && x < 400.0 - 1.0 && y > v0 + 200.0 + 1.0 && y < v0 + 300.0 - 1.0
    };
    let superior_segs: Vec<Seg> = segmentos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|(a, b)| a.1 < 0.0 && b.1 < 0.0)
        .collect();
    assert!(!superior_segs.is_empty());
    for (a, b) in &superior_segs {
        let meio = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        assert!(!no_recorte(meio), "linha dentro do recorte: {a:?} {b:?}");
    }
    // A aresta de dentro do recorte (x = 300, de y = 200 a 300) existe.
    assert!(superior_segs.iter().any(|(a, b)| (a.0 - 300.0).abs() <= TOL
        && (b.0 - 300.0).abs() <= TOL
        && ((a.1 - (v0 + 200.0)).abs() <= TOL
            || (a.1 - (v0 + 300.0)).abs() <= TOL
            || (b.1 - (v0 + 200.0)).abs() <= TOL)));
}

#[test]
fn chapa_de_155_mm_sai_a_cota_de_largura_com_uma_casa() {
    // Uma base de 915,5 mm: a cota de largura sai com as casas da cadeia (1), com a vírgula (278).
    let (p, m) = base_de(915.5);
    let v = externa(&p, m);
    let largura = cota_de_comprimento(&v, 915.5);
    assert_eq!(
        largura.ajustes,
        vec![
            VariavelCota {
                codigo: 271,
                valor: "1".into()
            },
            VariavelCota {
                codigo: 278,
                valor: "44".into()
            },
        ]
    );
    assert_eq!(texto_da_cota(&v.documento, largura), "915,5");
}

#[test]
fn cota_ligada_a_movel_religa_no_ponto_da_vista_depois_de_mudar_o_movel() {
    // Uma cota de largura da externa, depois de a base crescer de 900 para 1000 mm, religa no
    // mesmo ponto que a vista nova usa.
    let (mut p, m) = caixa_com_porta();
    let antes = externa(&p, m);
    let mut d: Documento2D = antes.documento.clone();
    let base = chapas_de_papel(&p, m, Papel::Base);
    alargar_base(&mut p, base, 1000.0);
    let aviso = religar_cotas(
        &p,
        &mut d,
        &projecao_externa(m),
        &ParametrosVista::default(),
    );
    assert!(aviso.is_empty(), "{aviso:?}");
    let depois = externa(&p, m);
    let religada = d
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.rotacao == 0.0 && (c.ponto14.x - c.ponto13.x).abs() > 900.0 => {
                Some(c.clone())
            }
            _ => None,
        })
        .expect("cota de largura religada");
    let nova = cota_de_comprimento(&depois, 1000.0);
    assert_eq!(religada.ponto13, nova.ponto13);
    assert_eq!(religada.ponto14, nova.ponto14);
}

#[test]
fn cota_ligada_a_lateral_religa_no_canto_nas_tres_vistas() {
    // A lateral direita vai para (950, 30, 0), com comprimento 850 e largura 560. O canto (x_max,
    // y_min, z_max) cai em (932, 850) na frontal, (932, -1170) na superior e (2120, 850) na lateral.
    for (vista, antes, depois) in [
        (0u8, (882.0, 800.0), (932.0, 850.0)),
        (1, (882.0, -1200.0), (932.0, -1170.0)),
        (2, (2100.0, 800.0), (2120.0, 850.0)),
    ] {
        let (mut p, m) = caixa_com_porta();
        let lateral = chapas_de_papel(&p, m, Papel::LateralDireita);
        let mut d = documento_com(cota_ligada(lateral, [true, false, true], vista, antes));
        let ligacao = primeira_cota(&d).ligacoes[0].objeto;
        p.transacao("mexer na lateral", |tx| {
            tx.alterar(lateral, |c: &mut Chapa| {
                c.posicao.translacao = [950.0, 30.0, 0.0];
                c.comprimento = mm(850.0);
                c.largura = mm(560.0);
            })
        })
        .expect("mexer na lateral");
        let avisos = religar_cotas(
            &p,
            &mut d,
            &projecao_externa(m),
            &ParametrosVista::default(),
        );
        assert!(avisos.is_empty(), "vista {vista}: {avisos:?}");
        let c = primeira_cota(&d);
        assert!(
            (c.ponto13.x - depois.0).abs() <= TOL && (c.ponto13.y - depois.1).abs() <= TOL,
            "vista {vista}: ponta em {:?}",
            (c.ponto13.x, c.ponto13.y)
        );
        assert_eq!(
            c.ligacoes[0].objeto, ligacao,
            "vista {vista}: a ligação fica"
        );
    }
}

#[test]
fn cota_ligada_a_chapa_de_outro_movel_ou_na_vista_3_fica_como_esta() {
    // Chapa de outro móvel, ou vista que a externa não tem (3): LigacaoNaoAvaliavel, e o
    // documento não muda.
    let (mut p, m) = caixa_com_porta();
    let amb = ambiente(&mut p, "B", None);
    let outro = movel(
        &mut p,
        amb,
        "Outro",
        Transformacao::translacao(3000.0, 0.0, 0.0),
        (900.0, 600.0, 800.0),
    );
    let do_outro = chapas_de_papel(&p, outro, Papel::LateralDireita);
    let lateral = chapas_de_papel(&p, m, Papel::LateralDireita);
    for (chapa_ligada, vista) in [(do_outro, 0u8), (lateral, 3u8)] {
        let mut d = documento_com(cota_ligada(
            chapa_ligada,
            [true, false, true],
            vista,
            (882.0, 800.0),
        ));
        let antes = d.clone();
        let avisos = religar_cotas(
            &p,
            &mut d,
            &projecao_externa(m),
            &ParametrosVista::default(),
        );
        assert!(
            avisos
                .iter()
                .any(|a: &AvisoDaVista| a.codigo == CodigoDeAviso::LigacaoNaoAvaliavel),
            "vista {vista}: {avisos:?}"
        );
        assert_eq!(d, antes, "vista {vista}: o documento não muda");
    }
}

#[test]
fn casas_ao_religar_seguem_a_sequencia_da_marcenaria() {
    // Base de 900 gerada na externa (271 = 0). Religada em sequência, a cota de largura pede as
    // casas da medida nova e nunca diminui (o ajuste 271 só sobe).
    let (mut p, m) = base_de(900.0);
    let v = externa(&p, m);
    let mut d = v.documento.clone();
    let base = chapas_de_papel(&p, m, Papel::Base);
    let inicial = primeira_cota(&d);
    assert_eq!(texto_da_cota(&d, inicial), "900");
    assert_eq!(casas_da_cota(inicial).as_deref(), Some("0"));
    for (largura, texto, casas) in [
        (915.5, "915,5", "1"),
        (900.0, "900", "1"),
        (900.25, "900,25", "2"),
        (915.5, "915,5", "2"),
    ] {
        alargar_base(&mut p, base, largura);
        let avisos = religar_cotas(
            &p,
            &mut d,
            &projecao_externa(m),
            &ParametrosVista::default(),
        );
        assert!(avisos.is_empty(), "{avisos:?}");
        let c = primeira_cota(&d);
        assert_eq!(texto_da_cota(&d, c), texto, "base de {largura}");
        assert_eq!(
            casas_da_cota(c).as_deref(),
            Some(casas),
            "271 com base de {largura}"
        );
    }
}

#[test]
fn cota_do_detalhe_sem_ajustes_religada_de_900_para_915_5_sai_916() {
    // O detalhe (não é marcenaria): a cota não tem ajuste 271 e não ganha um ao religar. O texto
    // sai com as casas padrão: 916.
    let (mut p, m) = base_de(900.0);
    let par = ParametrosVista::default();
    let mut d = gerar_detalhe_do_movel(&p, m, &par).documento;
    let antes = primeira_cota(&d);
    assert_eq!(texto_da_cota(&d, antes), "900");
    assert!(antes.ajustes.is_empty());
    let base = chapas_de_papel(&p, m, Papel::Base);
    alargar_base(&mut p, base, 915.5);
    let avisos = religar_cotas(&p, &mut d, &ProjecaoDaVista::Detalhe, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let depois = primeira_cota(&d);
    assert_eq!(texto_da_cota(&d, depois), "916");
    assert!(depois.ajustes.is_empty(), "{:?}", depois.ajustes);
}

#[test]
fn cota_do_detalhe_com_271_posto_a_mao_nao_ganha_casas_ao_religar() {
    // O 271 = "0" foi posto por quem desenha: fora da projeção de marcenaria, religar de 900 para
    // 915,5 não mexe nele.
    let (mut p, m) = base_de(900.0);
    let par = ParametrosVista::default();
    let mut d = gerar_detalhe_do_movel(&p, m, &par).documento;
    let a_mao = vec![VariavelCota {
        codigo: 271,
        valor: "0".into(),
    }];
    primeira_cota_mut(&mut d).ajustes = a_mao.clone();
    let base = chapas_de_papel(&p, m, Papel::Base);
    alargar_base(&mut p, base, 915.5);
    let avisos = religar_cotas(&p, &mut d, &ProjecaoDaVista::Detalhe, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let depois = primeira_cota(&d);
    assert_eq!(depois.ajustes, a_mao);
    assert_eq!(texto_da_cota(&d, depois), "916");
}

#[test]
fn cota_da_externa_sem_ajustes_religada_continua_sem_ajustes() {
    // Quem tirou os ajustes da cota da externa quer o estilo puro: religar não os traz de volta.
    let (mut p, m) = base_de(900.0);
    let mut d = externa(&p, m).documento;
    primeira_cota_mut(&mut d).ajustes.clear();
    let base = chapas_de_papel(&p, m, Papel::Base);
    alargar_base(&mut p, base, 915.5);
    let avisos = religar_cotas(
        &p,
        &mut d,
        &projecao_externa(m),
        &ParametrosVista::default(),
    );
    assert!(avisos.is_empty(), "{avisos:?}");
    let depois = primeira_cota(&d);
    assert!(depois.ajustes.is_empty(), "{:?}", depois.ajustes);
    assert_eq!(texto_da_cota(&d, depois), "916");
}

#[test]
fn detalhe_antigo_com_a_caixa_com_porta_nao_muda() {
    // O detalhe (vista antiga) da caixa com porta: 26 entidades, as cinco cotas na ordem, sem
    // ajustes, e os três títulos nos mesmos lugares de sempre.
    let (p, m) = caixa_com_porta();
    let v = gerar_detalhe_do_movel(&p, m, &ParametrosVista::default());
    assert_eq!(v.documento.modelo.len(), 26);
    let achadas: Vec<(String, f64, f64)> = cotas(&v)
        .into_iter()
        .map(|c| {
            (
                texto_da_cota(&v.documento, c),
                c.ponto_definicao.x,
                c.ponto_definicao.y,
            )
        })
        .collect();
    let esperadas = [
        ("900", 900.0, 1150.0),
        ("800", -350.0, 800.0),
        ("618", -350.0, -600.0),
        ("618", 2118.0, 1150.0),
        ("800", 2468.0, 800.0),
    ];
    assert_eq!(achadas.len(), esperadas.len(), "{achadas:?}");
    for ((texto, x, y), (et, ex, ey)) in achadas.iter().zip(esperadas) {
        assert_eq!(texto, et);
        assert!(
            (x - ex).abs() <= TOL && (y - ey).abs() <= TOL,
            "{texto}: {x}, {y}"
        );
    }
    for c in cotas(&v) {
        assert!(c.ajustes.is_empty(), "{:?}", c.ajustes);
    }
    for (nome, x, y) in [
        ("FRONTAL", 450.0, -187.5),
        ("SUPERIOR", 450.0, -1405.5),
        ("LATERAL ESQ.", 1809.0, -187.5),
    ] {
        let t = texto_de(&v, nome);
        assert!(
            (t.posicao.x - x).abs() <= TOL && (t.posicao.y - y).abs() <= TOL,
            "{nome}: {:?}",
            (t.posicao.x, t.posicao.y)
        );
    }
}

#[test]
fn bancada_sai_em_cima_sem_mudar_as_cotas_gerais() {
    // A bancada (40 mm) fica em z de 800 a 840: aparece na frontal como polilinha da placa, e as
    // cotas gerais não mudam.
    let (mut p, m) = caixa_com_porta();
    let sem = externa(&p, m);
    let mat = material(&mut p);
    p.transacao("bancada", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            mv.bancada = Some(BancadaVisual::com_material(mat));
        })
    })
    .expect("bancada");
    let com = externa(&p, m);
    let pares = |v: &Vista| -> Vec<(Vetor3D, Vetor3D)> {
        cotas(v)
            .into_iter()
            .map(|c| (c.ponto13, c.ponto14))
            .collect()
    };
    assert_eq!(
        pares(&sem),
        pares(&com),
        "a altura cotada não muda com a bancada"
    );
    let placa = lados_das_polilinhas(&com, camadas::CHAPA);
    assert!(
        tem_lado(&placa, (0.0, 800.0), (900.0, 800.0)),
        "a frente da placa em z = 800: {placa:?}"
    );
    assert!(
        tem_lado(&placa, (0.0, 840.0), (900.0, 840.0)),
        "a frente da placa em z = 840: {placa:?}"
    );
    assert!(segmentos(&sem, camadas::CHAPA).len() < segmentos(&com, camadas::CHAPA).len());
}

#[test]
fn bancada_com_avanco_empurra_o_titulo_de_cima_para_baixo_da_placa() {
    // Avanço de 20 mm: a placa passa 20 mm da frente. O título SUPERIOR sai abaixo dela, e nenhuma
    // linha de chapa corta a faixa do texto. A 1:10 e a 1:15 os números são estes.
    for (escala, titulo_y, placa_ate) in [(10.0, -795.5, -758.0), (15.0, -874.25, -818.0)] {
        let (mut p, m) = caixa_com_porta();
        let mat = material(&mut p);
        p.transacao("bancada", |tx| {
            tx.alterar(m, |mv: &mut Movel| {
                mv.bancada = Some(BancadaVisual {
                    material: mat,
                    espessura_mm: 40.0,
                    avanco_frontal_mm: 20.0,
                });
            })
        })
        .expect("bancada");
        let par = ParametrosVista {
            escala,
            ..ParametrosVista::default()
        };
        let v = gerar_detalhe_de_marcenaria(&p, m, ConteudoDaMarcenaria::Externa, &par);
        let t = texto_de(&v, "SUPERIOR");
        assert!(
            (t.posicao.y - titulo_y).abs() <= TOL,
            "1:{escala}: título em {}",
            t.posicao.y
        );
        let (ty, alt) = (t.posicao.y, t.altura);
        let linhas = segmentos(&v, camadas::CHAPA);
        for (a, b) in &linhas {
            let (lo, hi) = (a.1.min(b.1), a.1.max(b.1));
            assert!(
                !(lo < ty + alt - TOL && hi > ty + TOL),
                "1:{escala}: linha {a:?}-{b:?} corta o título"
            );
        }
        let mais_baixa = linhas
            .iter()
            .map(|(a, b)| a.1.min(b.1))
            .fold(f64::INFINITY, f64::min);
        assert!(
            (mais_baixa - placa_ate).abs() <= TOL,
            "1:{escala}: a placa vai até {mais_baixa}"
        );
    }
}

#[test]
fn sem_bancada_o_titulo_de_cima_fica_em_menos_775_5_a_1_10() {
    let (p, m) = caixa_com_porta();
    let par = ParametrosVista {
        escala: 10.0,
        ..ParametrosVista::default()
    };
    let v = gerar_detalhe_de_marcenaria(&p, m, ConteudoDaMarcenaria::Externa, &par);
    let t = texto_de(&v, "SUPERIOR");
    assert!((t.posicao.y - (-775.5)).abs() <= TOL, "{}", t.posicao.y);
}

#[test]
fn titulo_leva_o_numero_do_movel_e_a_definir_sem_numero() {
    let (mut p, m) = caixa_com_porta();
    let sem_numero = externa(&p, m);
    assert!(
        textos(&sem_numero).contains(&"A DEFINIR ARMÁRIO".to_owned()),
        "{:?}",
        textos(&sem_numero)
    );
    // O título fica acima da linha da cota de largura da frontal (a de cima).
    let linha_da_largura = cotas(&sem_numero)[0].ponto_definicao.y;
    let titulo_y = texto_de(&sem_numero, "A DEFINIR ARMÁRIO").posicao.y;
    assert!(
        titulo_y > linha_da_largura,
        "título {titulo_y} abaixo da cota {linha_da_largura}"
    );
    p.transacao("numerar", |tx| {
        tx.numerar_moveis_sem_numero();
        Ok(())
    })
    .expect("numerar");
    // O ambiente do helper já nasce com o código 1 (a transação dá o código), então o número é A-01.
    let com_numero = externa(&p, m);
    assert!(
        textos(&com_numero).contains(&"A-01 ARMÁRIO".to_owned()),
        "{:?}",
        textos(&com_numero)
    );
}

/// O projeto com o código de todo ambiente em 0, como um arquivo antigo o guardou (a transação não
/// deixa; o mesmo truque de `marcenaria_quadros.rs`).
fn com_codigo_do_ambiente_zero(p: &Projeto) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    let ambientes = json["ambientes"]
        .as_object_mut()
        .expect("ambientes é um objeto");
    for ambiente in ambientes.values_mut() {
        ambiente["codigo"] = serde_json::json!(0);
    }
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

#[test]
fn titulo_com_numero_e_ambiente_sem_codigo_sai_a_definir() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::identidade(),
        (900.0, 600.0, 800.0),
    );
    p.transacao("número do móvel", |tx| {
        tx.alterar_meta(|meta| meta.proximo_numero_movel = 4);
        tx.alterar(m, |mv: &mut Movel| mv.numero = 3)
    })
    .expect("número do móvel");
    let p = com_codigo_do_ambiente_zero(&p);
    let v = externa(&p, m);
    assert!(
        textos(&v).contains(&"A DEFINIR ARMÁRIO".to_owned()),
        "{:?}",
        textos(&v)
    );
}

#[test]
fn titulo_da_externa_e_o_quadro_de_pecas_comecam_com_o_mesmo_numero() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    p.transacao("código do ambiente", |tx| {
        tx.alterar(amb, |a: &mut Ambiente| a.codigo = 1)
    })
    .expect("código do ambiente");
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::identidade(),
        (900.0, 600.0, 800.0),
    );
    p.transacao("número do móvel", |tx| {
        tx.alterar_meta(|meta| meta.proximo_numero_movel = 4);
        tx.alterar(m, |mv: &mut Movel| mv.numero = 3)
    })
    .expect("número do móvel");
    let titulo = textos(&externa(&p, m))
        .into_iter()
        .find(|t| t.ends_with("ARMÁRIO"))
        .expect("título da externa");
    let numero = titulo.split(' ').next().expect("número").to_owned();
    assert_eq!(numero, "A-03");
    let quadro = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::QuadroDePecas { pagina: 0 },
        &ParametrosVista::default(),
    );
    assert!(
        textos(&quadro)
            .iter()
            .any(|t| t.starts_with(&format!("PEÇAS DO MÓVEL {numero} "))),
        "{:?}",
        textos(&quadro)
    );
}

#[test]
fn ids_das_entidades_sao_unicos_com_porta_e_bancada() {
    let (mut p, m) = caixa_com_porta();
    let mat = material(&mut p);
    p.transacao("bancada", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            mv.bancada = Some(BancadaVisual::com_material(mat));
        })
    })
    .expect("bancada");
    let v = externa(&p, m);
    let mut vistos = BTreeSet::new();
    for e in &v.documento.modelo {
        assert!(vistos.insert(e.id.uuid()), "id repetido: {:?}", e.id.uuid());
    }
    assert!(vistos.len() > 1);
}

#[test]
fn regerar_da_os_mesmos_ids_e_o_mesmo_documento() {
    let (p, m) = caixa_com_porta();
    let a = externa(&p, m);
    let b = externa(&p, m);
    assert_eq!(a.documento, b.documento);
    assert_eq!(a.avisos, b.avisos);
}

#[test]
fn movel_sem_chapas_sai_vazio_com_aviso() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_nu(&mut p, amb, "Vazio");
    let v = externa(&p, m);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(codigos(&v), vec![CodigoDeAviso::MovelSemChapas]);
}

#[test]
fn posicao_com_nan_nao_chega_ao_desenho() {
    // A transação recusa a chapa com posição em NaN, então o desenho nunca a vê. Um móvel sem
    // chapa válida sai como sem chapas com corpo, sem pânico.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Torto");
    let torta = chapa(
        m,
        mat,
        Papel::Base,
        900.0,
        600.0,
        rot(IDENT, [f64::NAN, 0.0, 0.0]),
    );
    let recusada = p.transacao("torta", |tx| Ok(tx.inserir(torta)));
    assert!(recusada.is_err(), "posição em NaN é recusada");
    let v = externa(&p, m);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(codigos(&v), vec![CodigoDeAviso::MovelSemChapas]);
}

#[test]
fn linha_nao_ocultada_tem_um_aviso_por_vista_mesmo_com_varias_pecas() {
    // Duas peças inclinadas e atrás delas uma base: um só aviso, com a contagem das duas.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let inclinada = [[1.0, 0.0, 0.0], [0.0, s, -s], [0.0, s, s]];
    for x in [0.0, 450.0] {
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Porta,
                450.0,
                800.0,
                rot(inclinada, [x, 0.0, 0.0]),
            ),
        );
    }
    let v = externa(&p, m);
    let avisos: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::LinhaNaoOcultada)
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", v.avisos);
    assert!(
        avisos[0].mensagem.starts_with("2 peça(s)"),
        "{}",
        avisos[0].mensagem
    );
}

#[test]
fn cota_de_155_mantem_as_casas_depois_de_religar_e_no_dxf() {
    // Gerada com 900 (nenhuma casa) e religada para 915,5: a casa que a cota ganhou (271) e a
    // vírgula (278) vão para o DXF, e o texto lido dele é "915,5".
    let (mut p, m) = base_de(900.0);
    let mut v = externa(&p, m);
    assert_eq!(
        texto_da_cota(&v.documento, primeira_cota(&v.documento)),
        "900"
    );
    let base = chapas_de_papel(&p, m, Papel::Base);
    alargar_base(&mut p, base, 915.5);
    let avisos = religar_cotas(
        &p,
        &mut v.documento,
        &projecao_externa(m),
        &ParametrosVista::default(),
    );
    assert!(avisos.is_empty(), "{avisos:?}");
    let religada = cota_de_comprimento(&v, 915.5);
    assert_eq!(texto_da_cota(&v.documento, religada), "915,5");
    let gravado = cad2d::vistas::para_dxf(&v).expect("gravar o DXF");
    let lido = cad2d::dxf::ler_dxf(&gravado.bytes).expect("ler o DXF");
    let textos_lidos: Vec<String> = lido
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(texto_da_cota(&lido.documento, c)),
            _ => None,
        })
        .collect();
    assert!(
        textos_lidos.contains(&"915,5".to_owned()),
        "{textos_lidos:?}"
    );
}
