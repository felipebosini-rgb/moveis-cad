//! Detalhamento de marcenaria, M2: a interna do trecho, de frente e sem as portas. Caixa e título;
//! as portas não mudam nada; o fundo de 6 mm some sob as laterais; as divisórias e as prateleiras
//! cotam pela chapa gravada; a prateleira inclinada não entra e avisa; as colunas estreitas vão para
//! fora; cinco alturas dão quatro cadeias; religar segue a chapa; DXF e casas ida e volta; e a
//! prancha mostra a interna, com o trecho que o móvel não tem recusado.

mod comum_prancha;
mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::cotas::texto_da_cota;
use cad2d::prancha::{EstadoDaVista, gerar_vista};
use cad2d::vistas::{
    AvisoDaVista, CodigoDeAviso, ParametrosVista, ProjecaoDaVista, Vista,
    gerar_detalhe_de_marcenaria, religar_cotas,
};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Ambiente, Base, Caixa, Canto, Chapa, Conteudo, ConteudoDaMarcenaria, Cota, Documento2D,
    Entidade2D, Forma2D, Id, IdQualquer, Lado, LigacaoObjeto, Medida, Movel, NomeTabela,
    PadraoConstrutivo, Papel, Passa, Projeto, Receita, ReferenciaObjeto, Tampo, TipoCota,
    TipoDaVista, TipoDeCanto, Transformacao, Vao, Vetor3D,
};

/// Tolerância para comparar coordenadas de desenho (mm).
const TOL: f64 = 1e-3;

const IDENT: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Lateral do helper: comprimento em Z, largura em Y, espessura em -X (a partir da translação).
const LATERAL: [[f64; 3]; 3] = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];

/// Porta e fundo: comprimento em X, largura em Z, espessura em -Y.
const PORTA: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];

/// Um segmento do desenho, em mm.
type Seg = ((f64, f64), (f64, f64));

fn params(cotas: bool) -> ParametrosVista {
    ParametrosVista {
        escala: 20.0,
        cotas,
        ..Default::default()
    }
}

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

/// O móvel de 900 x 600 x 800 sem porta (base, tampo e duas laterais), com `largura` na base e no
/// tampo e a lateral direita nela. Sem receita: só o trecho A.
fn caixa_com_largura(largura: f64) -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let mat = material(&mut p);
    let m = movel_nu(&mut p, amb, "Armário");
    let pecas = [
        chapa(
            m,
            mat,
            Papel::Base,
            largura,
            600.0,
            rot(IDENT, [0.0, 0.0, 0.0]),
        ),
        chapa(
            m,
            mat,
            Papel::Tampo,
            largura,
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
            rot(LATERAL, [largura, 0.0, 0.0]),
        ),
    ];
    for c in pecas {
        inserir(&mut p, c);
    }
    (p, m)
}

fn caixa_sem_porta() -> (Projeto, Id<Movel>) {
    caixa_com_largura(900.0)
}

/// Muda a largura da caixa de `caixa_com_largura` numa transação: base, tampo e a lateral direita.
fn alargar(p: &mut Projeto, m: Id<Movel>, largura: f64) {
    let base = chapas_de_papel(p, m, Papel::Base);
    let tampo = chapas_de_papel(p, m, Papel::Tampo);
    let lateral = chapas_de_papel(p, m, Papel::LateralDireita);
    p.transacao("alargar", |tx| {
        for id in [base, tampo] {
            tx.alterar(id, |c: &mut Chapa| {
                c.comprimento = mm(largura);
            })?;
        }
        // A lateral direita fica com a face de fora em `largura` (a translação dela é a largura).
        tx.alterar(lateral, |c: &mut Chapa| {
            c.posicao.translacao[0] = largura;
        })
    })
    .expect("alargar");
}

fn chapas_de_papel(p: &Projeto, m: Id<Movel>, papel: Papel) -> Id<Chapa> {
    p.chapas_do_movel(m)
        .find(|(_, c)| c.papel == papel)
        .map(|(id, _)| id)
        .expect("chapa do papel")
}

fn projecao(m: Id<Movel>) -> ProjecaoDaVista {
    ProjecaoDaVista::DetalheDeMarcenaria {
        movel: m,
        conteudo: ConteudoDaMarcenaria::Interna { trecho: 0 },
    }
}

fn interna(p: &Projeto, m: Id<Movel>, trecho: u8, cotas: bool) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::Interna { trecho },
        &params(cotas),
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

/// Os segmentos em micrômetros, ordenados: para comparar sem depender da ordem.
fn em_micrometros(segs: &[Seg]) -> Vec<[i64; 4]> {
    let mut v: Vec<[i64; 4]> = segs
        .iter()
        .map(|((a, b), (c, d))| [a, b, c, d].map(|x| (x * 1000.0).round() as i64))
        .collect();
    v.sort_unstable();
    v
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

fn codigos(v: &Vista) -> Vec<CodigoDeAviso> {
    v.avisos.iter().map(|a| a.codigo).collect()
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

/// As cadeias de um lado da vista, como texto: cada linha de cota com os textos dela (na ordem do
/// desenho, separados por "|"). `filtro` escolhe a linha (pelo x na vertical, pelo y na horizontal);
/// `mais_perto_primeiro` ordena as linhas. Com mais de uma linha, a última é o total: "a|b ; c = t".
fn lado(
    v: &Vista,
    vertical: bool,
    filtro: impl Fn(f64) -> bool,
    mais_perto_primeiro: bool,
) -> String {
    let mut grupos: BTreeMap<i64, Vec<(f64, String)>> = BTreeMap::new();
    for c in cotas(v) {
        let vertical_c = c.rotacao.abs() > 45.0;
        if vertical_c != vertical {
            continue;
        }
        let linha = if vertical {
            c.ponto_definicao.x
        } else {
            c.ponto_definicao.y
        };
        if !filtro(linha) {
            continue;
        }
        let (a, b) = if vertical {
            (c.ponto13.y, c.ponto14.y)
        } else {
            (c.ponto13.x, c.ponto14.x)
        };
        grupos
            .entry((linha * 1000.0).round() as i64)
            .or_default()
            .push((a.min(b), texto_da_cota(&v.documento, c)));
    }
    let mut linhas: Vec<(i64, Vec<(f64, String)>)> = grupos.into_iter().collect();
    for (_, cotas_da_linha) in linhas.iter_mut() {
        cotas_da_linha.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    if mais_perto_primeiro {
        linhas.sort_by_key(|(k, _)| std::cmp::Reverse(*k));
    } else {
        linhas.sort_by_key(|(k, _)| *k);
    }
    let textos_de: Vec<String> = linhas
        .iter()
        .map(|(_, cs)| {
            cs.iter()
                .map(|(_, t)| t.clone())
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect();
    match textos_de.split_last() {
        Some((total, cadeias)) if !cadeias.is_empty() => {
            format!("{} = {total}", cadeias.join(" ; "))
        }
        _ => textos_de.join(" ; "),
    }
}

/// As cotas de baixo (horizontais, abaixo do móvel).
fn embaixo(v: &Vista) -> String {
    lado(v, false, |y| y < 0.0, true)
}

/// As cotas da esquerda (verticais, com x negativo).
fn a_esquerda(v: &Vista) -> String {
    lado(v, true, |x| x < 0.0, true)
}

/// As cotas da direita (verticais, com x acima da caixa).
fn a_direita(v: &Vista, largura: f64) -> String {
    lado(v, true, move |x| x > largura, false)
}

/// O texto de cada linha de cota vertical, com o x da linha (do mais perto do móvel ao mais longe).
fn linhas_verticais(v: &Vista) -> Vec<(f64, String)> {
    let mut linhas: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for c in cotas(v) {
        if c.rotacao.abs() <= 45.0 {
            continue;
        }
        let x = (c.ponto_definicao.x * 1000.0).round() as i64;
        linhas
            .entry(x)
            .or_default()
            .push(texto_da_cota(&v.documento, c));
    }
    linhas
        .into_iter()
        .map(|(k, t)| (k as f64 / 1000.0, t.join("|")))
        .collect()
}

fn cota_de_linha_x(v: &Vista, x: f64) -> Vec<&Cota> {
    cotas(v)
        .into_iter()
        .filter(|c| c.rotacao.abs() > 45.0 && (c.ponto_definicao.x - x).abs() <= TOL)
        .collect()
}

fn avisos_de(v: &Vista, codigo: CodigoDeAviso) -> Vec<&AvisoDaVista> {
    v.avisos.iter().filter(|a| a.codigo == codigo).collect()
}

fn sem_avisos_de_vista_ruim(v: &Vista) {
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::AindaNaoDisponivel
                && a.codigo != CodigoDeAviso::VistaInvalida),
        "{:?}",
        v.avisos
    );
}

/// Uma divisória (chapa vertical, espessura em X) de `x0` a `x0 + 18`, de `z0` a `z1`.
fn divisoria(p: &mut Projeto, m: Id<Movel>, x0: f64, z0: f64, z1: f64) {
    let mat = material(p);
    inserir(
        p,
        chapa(
            m,
            mat,
            Papel::Divisoria,
            z1 - z0,
            600.0,
            rot(LATERAL, [x0 + 18.0, 0.0, z0]),
        ),
    );
}

/// Uma prateleira deitada de `x0` a `x1`, na altura `z0` (espessura de 18).
fn prateleira(p: &mut Projeto, m: Id<Movel>, x0: f64, x1: f64, z0: f64) {
    let mat = material(p);
    inserir(
        p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            x1 - x0,
            600.0,
            rot(IDENT, [x0, 0.0, z0]),
        ),
    );
}

#[test]
fn caixa_sai_com_as_cotas_gerais_e_o_titulo() {
    // Vão de 864 entre as laterais (18 cada), e altura de 764 entre base e tampo.
    let (p, m) = caixa_sem_porta();
    let v = interna(&p, m, 0, true);
    sem_avisos_de_vista_ruim(&v);
    assert!(!v.documento.modelo.is_empty());
    assert_eq!(embaixo(&v), "18|864|18 = 900");
    assert_eq!(a_esquerda(&v), "18|764|18 = 800");
    assert!(
        textos(&v).contains(&"INTERNA".to_owned()),
        "{:?}",
        textos(&v)
    );
}

#[test]
fn porta_nao_muda_o_desenho_nem_as_cotas() {
    // A porta é frente: não sai, não tapa e não entra nas cotas. Mudá-la de lugar não muda nada.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let porta = inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Porta,
            900.0,
            800.0,
            rot(PORTA, [0.0, 0.0, 0.0]),
        ),
    );
    let com = interna(&p, m, 0, true);
    p.transacao("mover porta", |tx| {
        tx.alterar(porta, |c: &mut Chapa| {
            c.posicao.translacao[0] += 200.0;
        })
    })
    .expect("mover a porta");
    let movida = interna(&p, m, 0, true);
    assert_eq!(com.documento, movida.documento);
    assert_eq!(com.avisos, movida.avisos);
    // Sem a porta, o desenho e as cotas são os mesmos (as chapas são as da caixa sem porta).
    let (q, n) = caixa_sem_porta();
    let sem = interna(&q, n, 0, true);
    assert_eq!(
        em_micrometros(&segmentos(&com, camadas_chapa())),
        em_micrometros(&segmentos(&sem, camadas_chapa()))
    );
    assert_eq!(textos_das_cotas(&com), textos_das_cotas(&sem));
}

fn camadas_chapa() -> &'static str {
    cad2d::vistas::camadas::CHAPA
}

fn textos_das_cotas(v: &Vista) -> Vec<String> {
    cotas(v)
        .into_iter()
        .map(|c| texto_da_cota(&v.documento, c))
        .collect()
}

#[test]
fn fundo_de_6_mm_nao_risca_as_bordas_da_caixa() {
    // O fundo (878 x 778, de x 11 a 889 e de z 11 a 789) fica atrás: as laterais, a base e o tampo
    // tapam as bordas dele. Os segmentos saem iguais aos da caixa sem o fundo.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::Fundo,
            878.0,
            778.0,
            rot(PORTA, [11.0, 600.0, 11.0]),
        ),
    );
    let com = interna(&p, m, 0, true);
    let (q, n) = caixa_sem_porta();
    let sem = interna(&q, n, 0, true);
    let segs = segmentos(&com, camadas_chapa());
    // Nenhum segmento tem as duas pontas sobre uma borda do fundo (x 11, x 889, z 11 ou z 789).
    let sobre_a_borda =
        |x: f64, z: f64| near(x, 11.0) || near(x, 889.0) || near(z, 11.0) || near(z, 789.0);
    for ((a, b), (c, d)) in &segs {
        assert!(
            !(sobre_a_borda(*a, *b) && sobre_a_borda(*c, *d)),
            "segmento sobre a borda do fundo: {:?}",
            ((a, b), (c, d))
        );
    }
    assert_eq!(
        em_micrometros(&segs),
        em_micrometros(&segmentos(&sem, camadas_chapa()))
    );
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

#[test]
fn divisoria_deslocada_a_mao_segue_a_chapa_gravada() {
    // Divisória de 18 mm com a face esquerda em 448,3 (7,3 mm fora do meio): os vãos saem
    // 430,3 e 415,7, e a soma fecha em 900.
    let (mut p, m) = caixa_sem_porta();
    divisoria(&mut p, m, 448.3, 18.0, 782.0);
    let v = interna(&p, m, 0, true);
    assert_eq!(embaixo(&v), "18|430,3|18|415,7|18 = 900");
    assert_eq!(a_esquerda(&v), "18|764|18 = 800");
}

#[test]
fn prateleira_inclinada_nao_entra_na_cadeia_e_avisa() {
    // Prateleira girada 10 graus em Y: não é alinhada, então não divide vão nem entra nas cotas. A
    // soma continua fechando, e sai um aviso de cotas incompletas.
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let (s, c) = (10.0_f64.to_radians().sin(), 10.0_f64.to_radians().cos());
    let giro_y = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            864.0,
            600.0,
            rot(giro_y, [18.0, 0.0, 400.0]),
        ),
    );
    let v = interna(&p, m, 0, true);
    assert_eq!(embaixo(&v), "18|864|18 = 900");
    assert_eq!(a_esquerda(&v), "18|764|18 = 800");
    assert_eq!(
        avisos_de(&v, CodigoDeAviso::CotasIncompletas).len(),
        1,
        "{:?}",
        v.avisos
    );
}

#[test]
fn coluna_estreita_vai_para_fora_e_a_larga_do_meio_tem_linha_a_100_mm() {
    // Quatro vãos, cada um com uma prateleira própria (para as colunas terem pontos diferentes):
    // 282 (primeira, à esquerda), 102 (estreita, à esquerda), 262 (do meio, com a linha 100 mm da
    // face: 438 + 100) e 164 (última, à direita).
    let (mut p, m) = caixa_com_largura(900.0);
    divisoria(&mut p, m, 300.0, 18.0, 782.0);
    divisoria(&mut p, m, 420.0, 18.0, 782.0);
    divisoria(&mut p, m, 700.0, 18.0, 782.0);
    prateleira(&mut p, m, 18.0, 300.0, 400.0);
    prateleira(&mut p, m, 318.0, 420.0, 300.0);
    prateleira(&mut p, m, 438.0, 700.0, 500.0);
    prateleira(&mut p, m, 718.0, 882.0, 600.0);
    let v = interna(&p, m, 0, true);
    let linhas = linhas_verticais(&v);
    let xs: Vec<f64> = linhas.iter().map(|(x, _)| *x).collect();
    assert!(xs.contains(&538.0), "linha do meio em 538: {xs:?}");
    let do_meio = linhas
        .iter()
        .find(|(x, _)| *x == 538.0)
        .expect("meio")
        .1
        .clone();
    assert_eq!(do_meio, "18|482|18|264|18");
    assert!(xs.contains(&-140.0) && xs.contains(&-280.0), "{xs:?}");
    assert!(xs.contains(&1040.0), "última à direita: {xs:?}");
    assert_eq!(
        cota_de_linha_x(&v, -140.0).len(),
        5,
        "a primeira coluna, à esquerda, na faixa 0"
    );
    let a_direita_do_todo = a_direita(&v, 900.0);
    assert_eq!(a_direita_do_todo, "18|582|18|164|18");
}

#[test]
fn cinco_alturas_diferentes_dao_quatro_cadeias_e_aviso() {
    // Cinco divisórias, cada uma numa faixa de altura própria: cinco cadeias distintas, e só quatro
    // saem (as de mais pontos, empate pela mais baixa). Sai o aviso de cotas incompletas.
    let (mut p, m) = caixa_sem_porta();
    for (i, z) in [18.0, 100.0, 200.0, 300.0, 400.0].iter().enumerate() {
        divisoria(&mut p, m, 300.0 + 100.0 * i as f64, *z, z + 82.0);
    }
    let v = interna(&p, m, 0, true);
    assert_eq!(
        embaixo(&v),
        "18|282|18|564|18 ; 18|382|18|464|18 ; 18|482|18|364|18 ; 18|582|18|264|18 = 900"
    );
    assert!(!avisos_de(&v, CodigoDeAviso::CotasIncompletas).is_empty());
}

#[test]
fn religar_segue_a_chapa_e_regerar_da_o_mesmo() {
    // Caixa de 900 religada a 1000 (base, tampo e lateral direita andam juntos): as cotas ficam
    // iguais às da vista regerada, por id, na posição e no texto.
    let (mut p, m) = caixa_sem_porta();
    let mut v = interna(&p, m, 0, true);
    alargar(&mut p, m, 1000.0);
    let avisos = religar_cotas(&p, &mut v.documento, &projecao(m), &params(true));
    assert!(avisos.is_empty(), "{avisos:?}");
    let regerada = interna(&p, m, 0, true);
    let por_id: BTreeMap<_, _> = regerada
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some((e.id, c.clone())),
            _ => None,
        })
        .collect();
    let mut conferidas = 0;
    for e in &v.documento.modelo {
        let Forma2D::Cota(c) = &e.forma else { continue };
        let r = por_id.get(&e.id).expect("a cota existe na regerada");
        assert_eq!(c.ponto13, r.ponto13);
        assert_eq!(c.ponto14, r.ponto14);
        assert_eq!(
            texto_da_cota(&v.documento, c),
            texto_da_cota(&regerada.documento, r)
        );
        conferidas += 1;
    }
    assert!(conferidas > 0);
    assert_eq!(embaixo(&v), "18|964|18 = 1000");
}

#[test]
fn religar_meio_milimetro_cresce_a_casa_e_o_inverso_nao_tira() {
    // De 900 para 900,5: a cadeia ganha uma casa ao religar.
    let (mut p, m) = caixa_sem_porta();
    let mut v = interna(&p, m, 0, true);
    alargar(&mut p, m, 900.5);
    religar_cotas(&p, &mut v.documento, &projecao(m), &params(true));
    assert_eq!(embaixo(&v), "18|864,5|18 = 900,5");

    // De 900,5 para 900: o texto volta a "900", mas a casa gravada (271 = 1) fica.
    let (mut p2, m2) = caixa_com_largura(900.5);
    let mut v2 = interna(&p2, m2, 0, true);
    alargar(&mut p2, m2, 900.0);
    religar_cotas(&p2, &mut v2.documento, &projecao(m2), &params(true));
    let total = cotas(&v2)
        .into_iter()
        .find(|c| c.rotacao.abs() <= 45.0 && (c.ponto14.x - c.ponto13.x).abs() > 899.0)
        .expect("cota total");
    assert_eq!(texto_da_cota(&v2.documento, total), "900");
    let casas = total
        .ajustes
        .iter()
        .find(|a| a.codigo == 271)
        .map(|a| a.valor.clone());
    assert_eq!(casas.as_deref(), Some("1"));
}

#[test]
fn religar_sem_mudar_nada_nao_altera_o_documento() {
    let (p, m) = caixa_sem_porta();
    let v = interna(&p, m, 0, true);
    let mut d: Documento2D = v.documento.clone();
    let avisos = religar_cotas(&p, &mut d, &projecao(m), &params(true));
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(d, v.documento);
    let outra = interna(&p, m, 0, true);
    assert_eq!(outra.documento, v.documento);
    assert_eq!(outra.avisos, v.avisos);
}

fn movel_de_dois_trechos() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Balcão",
        Transformacao::translacao(0.0, 0.0, 0.0),
        (900.0, 600.0, 800.0),
    );
    let mat = material(&mut p);
    let caixa = Caixa {
        largura: mm(450.0),
        altura: mm(720.0),
        profundidade: mm(560.0),
        material_caixa: mat,
        material_fundo: mat,
        material_frente: mat,
        material_fita_caixa: None,
        material_fita_frente: None,
        tampo: Tampo::Travessas { largura: mm(80.0) },
        base: Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
        lateral_a_vista: [false, false],
    };
    let vazio = || Vao {
        no: 0,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    let mut receita = Receita::um_trecho(
        1,
        caixa,
        vazio(),
        Vec::new(),
        PadraoConstrutivo::default(),
        1,
    );
    let mut segundo = receita.trechos[0].clone();
    segundo.interior = Vao {
        no: 101,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    receita.trechos.push(segundo);
    receita.cantos = vec![Canto {
        virada: Lado::Esquerda,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }];
    receita.proximo_no = 200;
    p.transacao("receita de dois trechos", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(receita))
    })
    .expect("receita de dois trechos");
    (p, m)
}

#[test]
fn movel_sem_chapas_e_trecho_sem_chapas_saem_vazios_com_um_aviso() {
    // Móvel sem nenhuma chapa: um aviso, vazio, sem pânico.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_nu(&mut p, amb, "Vazio");
    let v = interna(&p, m, 0, true);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(codigos(&v), vec![CodigoDeAviso::MovelSemChapas]);
    assert_eq!(v.avisos[0].objeto, Some(IdQualquer::de(m)));

    // Trecho B sem chapas (as chapas do móvel de dois trechos são do trecho A, manuais).
    let (p2, m2) = movel_de_dois_trechos();
    let b = interna(&p2, m2, 1, true);
    assert!(b.documento.modelo.is_empty());
    assert_eq!(codigos(&b), vec![CodigoDeAviso::MovelSemChapas]);
    assert_eq!(b.avisos[0].objeto, Some(IdQualquer::de(m2)));
    assert_eq!(
        b.avisos[0].mensagem,
        "O trecho B do móvel não tem chapas com corpo para desenhar."
    );
    let a = interna(&p2, m2, 0, true);
    assert!(
        !codigos(&a).contains(&CodigoDeAviso::MovelSemChapas),
        "{:?}",
        a.avisos
    );
}

#[test]
fn ligacao_a_movel_e_mantida_na_interna() {
    let (p, m) = caixa_sem_porta();
    let mut c = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(100.0, 0.0, 0.0),
        ..Cota::default()
    };
    c.ligacoes[0].objeto = Some(LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Moveis,
            id: m.uuid(),
        },
        referencia: ReferenciaObjeto::Movel {
            x_max: true,
            y_max: false,
            z_max: false,
        },
        vista: 0,
    });
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    let antes = d.clone();
    let avisos = religar_cotas(&p, &mut d, &projecao(m), &params(true));
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].codigo, CodigoDeAviso::LigacaoNaoAvaliavel);
    assert_eq!(d.modelo[0], antes.modelo[0]);
}

#[test]
fn cotas_desligadas_nao_saem_mas_o_titulo_sai() {
    let (p, m) = caixa_sem_porta();
    let v = interna(&p, m, 0, false);
    assert!(cotas(&v).is_empty());
    assert!(textos(&v).contains(&"INTERNA".to_owned()));
    sem_avisos_de_vista_ruim(&v);
}

#[test]
fn dxf_ida_e_volta_guarda_textos_e_posicoes_das_cotas() {
    let (mut p, m) = caixa_sem_porta();
    divisoria(&mut p, m, 448.3, 18.0, 782.0);
    let v = interna(&p, m, 0, true);
    let gravado = cad2d::vistas::para_dxf(&v).expect("gravar o DXF");
    let lido = cad2d::dxf::ler_dxf(&gravado.bytes).expect("ler o DXF");
    let lidas: Vec<&Cota> = lido
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .collect();
    let originais = cotas(&v);
    assert_eq!(lidas.len(), originais.len());
    for c in originais {
        let par = lidas
            .iter()
            .find(|l| {
                (l.ponto13.x - c.ponto13.x).abs() <= TOL
                    && (l.ponto13.y - c.ponto13.y).abs() <= TOL
                    && (l.ponto14.x - c.ponto14.x).abs() <= TOL
                    && (l.ponto14.y - c.ponto14.y).abs() <= TOL
            })
            .unwrap_or_else(|| panic!("cota {:?} não voltou", c.ponto13));
        assert_eq!(
            texto_da_cota(&v.documento, c),
            texto_da_cota(&lido.documento, par)
        );
        assert_eq!(c.texto_movido, par.texto_movido);
        assert!((c.ponto_texto.x - par.ponto_texto.x).abs() <= TOL);
        assert!((c.ponto_texto.y - par.ponto_texto.y).abs() <= TOL);
    }
}

#[test]
fn prancha_mostra_a_interna_e_recusa_o_trecho_que_o_movel_nao_tem() {
    // Trecho A de um móvel de um trecho: a vista desenha e a prancha a mostra pronta.
    let (mut p, m) = caixa_sem_porta();
    let v0 = interna(&p, m, 0, true);
    sem_avisos_de_vista_ruim(&v0);
    assert!(!v0.documento.modelo.is_empty());
    let id = vista_nova(
        &mut p,
        "Interna",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Interna { trecho: 0 },
        },
    );
    let g = gerar_vista(&p, id, Default::default(), &Default::default());
    assert!(matches!(g.estado, EstadoDaVista::Pronta), "{:?}", g.estado);
    assert!(!g.exibicao.primitivas.is_empty());

    let id_b = vista_nova(
        &mut p,
        "Interna B",
        20,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Interna { trecho: 1 },
        },
    );
    let g_b = gerar_vista(&p, id_b, Default::default(), &Default::default());
    match &g_b.estado {
        EstadoDaVista::Indisponivel(motivo) => {
            assert_eq!(motivo, "O móvel não tem o trecho B: ele tem 1 trecho(s).")
        }
        outro => panic!("deveria estar indisponível: {outro:?}"),
    }
}

#[test]
fn movel_de_dois_trechos_aceita_a_e_b_e_recusa_c() {
    let (p, m) = movel_de_dois_trechos();
    for trecho in [0u8, 1] {
        let v = interna(&p, m, trecho, true);
        sem_avisos_de_vista_ruim(&v);
        if trecho == 0 {
            assert!(!v.documento.modelo.is_empty(), "o trecho A sai desenhado");
        }
    }
    let c = interna(&p, m, 2, true);
    assert!(c.documento.modelo.is_empty());
    assert_eq!(codigos(&c), vec![CodigoDeAviso::VistaInvalida]);
    assert_eq!(
        c.avisos[0].mensagem,
        "O móvel não tem o trecho C: ele tem 2 trecho(s)."
    );
}

#[test]
fn ligacao_a_chapa_do_proprio_movel_e_avaliada_e_a_de_outro_fica() {
    let (mut p, m) = caixa_sem_porta();
    let lateral = chapas_de_papel(&p, m, Papel::LateralDireita);
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(cota_ligada(
        lateral,
        [true, false, true],
        0,
        (0.0, 0.0),
    ))));
    let avisos = religar_cotas(&p, &mut d, &projecao(m), &params(true));
    assert!(avisos.is_empty(), "{avisos:?}");
    let c = match &d.modelo[0].forma {
        Forma2D::Cota(c) => c.clone(),
        _ => panic!("cota"),
    };
    assert_eq!((c.ponto13.x, c.ponto13.y), (882.0, 800.0));

    // Chapa de outro móvel: a ligação fica, com aviso, e a cota não anda.
    let amb = p.obter(m).expect("móvel").ambiente;
    let outro = movel_nu(&mut p, amb, "Outro");
    let mat = material(&mut p);
    let chapa_outra = inserir(
        &mut p,
        chapa(
            outro,
            mat,
            Papel::Base,
            300.0,
            300.0,
            rot(IDENT, [0.0, 0.0, 0.0]),
        ),
    );
    let mut d2 = Documento2D::novo();
    d2.modelo.push(Entidade2D::nova(Forma2D::Cota(cota_ligada(
        chapa_outra,
        [true, true, true],
        0,
        (5.0, 7.0),
    ))));
    let antes = d2.clone();
    let avisos2 = religar_cotas(&p, &mut d2, &projecao(m), &params(true));
    assert_eq!(avisos2.len(), 1, "{avisos2:?}");
    assert_eq!(avisos2[0].codigo, CodigoDeAviso::LigacaoNaoAvaliavel);
    assert_eq!(d2.modelo[0].forma, antes.modelo[0].forma);
}

#[test]
fn titulo_desligado_nao_sai_e_o_resto_nao_muda() {
    // Com `titulo` desligado, a prancha escreve o nome da janela: sem o texto, o resto é o mesmo.
    let (p, m) = caixa_sem_porta();
    let com = interna(&p, m, 0, true);
    let sem_titulo = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::Interna { trecho: 0 },
        &ParametrosVista {
            titulo: false,
            ..params(true)
        },
    );
    assert!(textos(&sem_titulo).is_empty(), "{:?}", textos(&sem_titulo));
    let sem_o_texto: Vec<Entidade2D> = com
        .documento
        .modelo
        .iter()
        .filter(|e| !matches!(e.forma, Forma2D::Texto(_)))
        .cloned()
        .collect();
    assert_eq!(sem_titulo.documento.modelo, sem_o_texto);
}

#[test]
fn frente_de_gaveta_inclinada_avisa() {
    // Frente de gaveta girada 10 graus: não é alinhada, então não entra na cadeia e avisa uma vez.
    // A porta inclinada do canto diagonal não conta (ela não é frente de gaveta).
    let (mut p, m) = caixa_sem_porta();
    let mat = material(&mut p);
    let (s, c) = (10.0_f64.to_radians().sin(), 10.0_f64.to_radians().cos());
    let giro = [[c, s, 0.0], [0.0, 0.0, -1.0], [-s, c, 0.0]];
    inserir(
        &mut p,
        chapa(
            m,
            mat,
            Papel::FrenteGaveta,
            500.0,
            200.0,
            rot(giro, [100.0, 0.0, 300.0]),
        ),
    );
    let v = interna(&p, m, 0, true);
    let incompletas = avisos_de(&v, CodigoDeAviso::CotasIncompletas);
    assert_eq!(incompletas.len(), 1, "{:?}", v.avisos);
    assert!(
        incompletas[0]
            .mensagem
            .starts_with("1 peça(s) inclinada(s)"),
        "{}",
        incompletas[0].mensagem
    );
    assert_eq!(a_esquerda(&v), "18|764|18 = 800");
    assert!(a_direita(&v, 900.0).is_empty(), "{}", a_direita(&v, 900.0));
}

#[test]
fn prateleira_em_vao_de_ate_50_mm_avisa_que_falta_medida() {
    // Vão de 32 mm entre duas divisórias, com uma prateleira só nele: a face dela em Z não sai em
    // nenhuma cadeia e o aviso de medida que falta aparece. Com outra prateleira de 18 a 400 na
    // mesma altura, a face já é cotada por outra coluna e o aviso some.
    let (mut p, m) = caixa_sem_porta();
    divisoria(&mut p, m, 400.0, 18.0, 782.0);
    divisoria(&mut p, m, 450.0, 18.0, 782.0);
    prateleira(&mut p, m, 418.0, 450.0, 300.0);
    let v = interna(&p, m, 0, true);
    let incompletas = avisos_de(&v, CodigoDeAviso::CotasIncompletas);
    assert_eq!(incompletas.len(), 1, "{:?}", v.avisos);
    assert_eq!(
        incompletas[0].mensagem,
        "Nem todas as medidas couberam na vista interna: confira no quadro de peças."
    );

    prateleira(&mut p, m, 18.0, 400.0, 300.0);
    let v2 = interna(&p, m, 0, true);
    assert!(
        avisos_de(&v2, CodigoDeAviso::CotasIncompletas).is_empty(),
        "{:?}",
        v2.avisos
    );
}

#[test]
fn coluna_estreita_prende_a_cota_na_prateleira_dela() {
    // Na coluna estreita (102 mm, de 318 a 420), a cota da linha x = -280 pega as faces da
    // prateleira dela (Z 400 e 418), não as da coluna vizinha. Os pontos saem em x = 318.
    let (mut p, m) = caixa_com_largura(900.0);
    divisoria(&mut p, m, 300.0, 18.0, 782.0);
    divisoria(&mut p, m, 420.0, 18.0, 782.0);
    prateleira(&mut p, m, 18.0, 300.0, 400.0);
    prateleira(&mut p, m, 318.0, 420.0, 400.0);
    prateleira(&mut p, m, 318.0, 420.0, 600.0);
    prateleira(&mut p, m, 438.0, 882.0, 500.0);
    let v = interna(&p, m, 0, true);
    let na_linha = cota_de_linha_x(&v, -280.0);
    assert_eq!(na_linha.len(), 7, "{:?}", linhas_verticais(&v));
    let na_prateleira: Vec<f64> = na_linha
        .iter()
        .flat_map(|c| [c.ponto13, c.ponto14])
        .filter(|q| near(q.y, 400.0) || near(q.y, 418.0))
        .map(|q| q.x)
        .collect();
    assert_eq!(na_prateleira.len(), 4, "{na_prateleira:?}");
    for x in na_prateleira {
        assert!(near(x, 318.0), "ponta em x = {x}, esperado 318");
    }
}

/// Uma cota linear com a ponta 0 ligada ao canto da chapa `chapa` (como em `marcenaria_m1a.rs`).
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
