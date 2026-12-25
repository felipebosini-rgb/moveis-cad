//! Detalhamento de marcenaria, M1b, com o motor: para todos os pontos de partida, a externa sai com
//! linhas e as 5 cotas gerais iguais à caixa do móvel conferida por outro caminho; nos retos sem
//! peça inclinada não há `LinhaNaoOcultada`; e a bancada do `cad2d`, em cada quadro, é a mesma caixa
//! da cena 3D, em móvel reto e em L.

use std::collections::BTreeSet;

use cad2d::vistas::{CodigoDeAviso, ParametrosVista, Vista, camadas, gerar_detalhe_de_marcenaria};
use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    BancadaVisual, Chapa, ConteudoDaMarcenaria, Forma2D, Id, ItemFerragem, Material, Medida, Movel,
    Papel, Projeto, RegraFuracao, TipoMaterial,
};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

/// Um segmento do desenho, em mm.
type Seg = ((f64, f64), (f64, f64));

/// Quadros do detalhe, na ordem da vista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quadro {
    Frontal,
    Superior,
    Lateral,
}

const QUADROS: [Quadro; 3] = [Quadro::Frontal, Quadro::Superior, Quadro::Lateral];

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// A caixa de uma chapa no sistema do móvel: os oito cantos, dos campos dela (comprimento, largura,
/// espessura e posição).
fn caixa_da_chapa(c: &Chapa) -> ([f64; 3], [f64; 3]) {
    let mut mn = [f64::INFINITY; 3];
    let mut mx = [f64::NEG_INFINITY; 3];
    let dims = [c.comprimento.mm(), c.largura.mm(), c.espessura.mm()];
    for k in 0..8 {
        let local = [
            if k & 1 != 0 { dims[0] } else { 0.0 },
            if k & 2 != 0 { dims[1] } else { 0.0 },
            if k & 4 != 0 { dims[2] } else { 0.0 },
        ];
        let no_movel = c.posicao.aplicar(local);
        for i in 0..3 {
            mn[i] = mn[i].min(no_movel[i]);
            mx[i] = mx[i].max(no_movel[i]);
        }
    }
    (mn, mx)
}

/// A caixa do móvel por outro caminho que o do `cad2d`: os oito cantos de cada chapa que conta na
/// caixa (o fechamento não conta), calculados dos campos da chapa (comprimento, largura, espessura e
/// posição). É a caixa cheia da chapa, como na cena 3D: um canto chanfrado não encolhe a caixa.
fn caixa_do_movel_no_teste(p: &Projeto, m: Id<Movel>) -> ([f64; 3], [f64; 3]) {
    let mut mn = [f64::INFINITY; 3];
    let mut mx = [f64::NEG_INFINITY; 3];
    for (_, c) in p.chapas_do_movel(m) {
        if !c.conta_na_caixa_do_movel() {
            continue;
        }
        let (a, b) = caixa_da_chapa(c);
        for i in 0..3 {
            mn[i] = mn[i].min(a[i]);
            mx[i] = mx[i].max(b[i]);
        }
    }
    (mn, mx)
}

/// A folga do detalhe (a mesma do `cad2d`: 12 mm vezes a escala do parâmetro padrão).
fn folga() -> f64 {
    12.0 * ParametrosVista::default().escala_valida()
}

/// Onde um ponto do móvel cai no quadro, na conta do detalhe (frontal, superior, lateral esquerda).
fn no_quadro(q: Quadro, [x, y, z]: [f64; 3], mn: [f64; 3], mx: [f64; 3]) -> (f64, f64) {
    let (w, d) = (mx[0] - mn[0], mx[1] - mn[1]);
    match q {
        Quadro::Frontal => (x - mn[0], z - mn[2]),
        Quadro::Superior => (x - mn[0], (y - mn[1]) - folga() - d),
        Quadro::Lateral => (w + folga() + (mx[1] - y), z - mn[2]),
    }
}

/// O retângulo `[h0, v0, h1, v1]` de uma caixa no quadro (a projeção de uma caixa é um retângulo).
fn rect_da_caixa(q: Quadro, a: [f64; 3], b: [f64; 3], mn: [f64; 3], mx: [f64; 3]) -> [f64; 4] {
    let mut r = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for x in [a[0], b[0]] {
        for y in [a[1], b[1]] {
            for z in [a[2], b[2]] {
                let (h, v) = no_quadro(q, [x, y, z], mn, mx);
                r = [r[0].min(h), r[1].min(v), r[2].max(h), r[3].max(v)];
            }
        }
    }
    r
}

/// A caixa de cada placa da bancada na cena 3D, no sistema do móvel (a mesma conta do teste de L
/// do `bancada_em_l_motor`).
fn caixas_da_bancada_na_cena(p: &Projeto, m: Id<Movel>) -> Vec<([f64; 3], [f64; 3])> {
    let inv = p.obter(m).expect("móvel").posicao.inversa();
    let cena = CenaVista::montar(p, &CenasImportadas::new());
    cena.objetos
        .iter()
        .filter(|o| o.referencia == ReferenciaObjeto::Bancada { movel: m })
        .map(|o| {
            let mut mn = [f64::INFINITY; 3];
            let mut mx = [f64::NEG_INFINITY; 3];
            for q in &o.malha.posicoes {
                let l = inv.aplicar(*q);
                for i in 0..3 {
                    mn[i] = mn[i].min(l[i]);
                    mx[i] = mx[i].max(l[i]);
                }
            }
            (mn, mx)
        })
        .collect()
}

/// Os retângulos das polilinhas da camada de chapa que são da bancada (são as únicas polilinhas
/// do detalhe), e o quadro em que cada uma está, pelo lugar dela.
fn retangulos_da_bancada(v: &Vista, mn: [f64; 3], mx: [f64; 3]) -> Vec<(Quadro, [f64; 4])> {
    let (w, _) = (mx[0] - mn[0], mx[1] - mn[1]);
    let f = folga();
    let mut saida = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camadas::CHAPA {
            continue;
        }
        let Forma2D::Polilinha(pl) = &e.forma else {
            continue;
        };
        let mut r = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for vt in &pl.vertices {
            r = [
                r[0].min(vt.x),
                r[1].min(vt.y),
                r[2].max(vt.x),
                r[3].max(vt.y),
            ];
        }
        let quadro = if r[0] >= w + f - 1e-6 {
            Quadro::Lateral
        } else if r[3] <= -f + 1e-6 {
            Quadro::Superior
        } else {
            Quadro::Frontal
        };
        saida.push((quadro, r));
    }
    saida
}

/// Os retângulos ordenados e arredondados, para comparar sem depender da ordem.
fn normaliza(rs: Vec<[f64; 4]>) -> Vec<[i64; 4]> {
    let mut v: Vec<[i64; 4]> = rs
        .into_iter()
        .map(|r| r.map(|x| (x * 1e6).round() as i64))
        .collect();
    v.sort();
    v
}

/// Se a matriz do sistema da chapa tem os três eixos paralelos aos da vista.
fn alinhada(r: &[[f64; 3]; 3]) -> bool {
    (0..3).all(|c| {
        let col = [r[0][c], r[1][c], r[2][c]];
        let grandes = col.iter().filter(|v| (v.abs() - 1.0).abs() <= 1e-6).count();
        let zeros = col.iter().filter(|v| v.abs() <= 1e-6).count();
        grandes == 1 && zeros == 2
    })
}

fn cotas_comprimentos(v: &Vista) -> Vec<f64> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(
                (c.ponto14.x - c.ponto13.x)
                    .abs()
                    .max((c.ponto14.y - c.ponto13.y).abs()),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn externa_de_todos_os_pontos_sai_com_linhas_e_as_cotas_gerais_certas() {
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        let v = gerar_detalhe_de_marcenaria(
            p,
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista::default(),
        );
        assert!(
            v.documento
                .modelo
                .iter()
                .any(|e| e.comuns.camada == camadas::CHAPA),
            "{partida:?}: a externa saiu sem linhas"
        );
        // As 5 cotas gerais: largura e altura da frontal, profundidade da superior, profundidade e
        // altura da lateral.
        let (mn, mx) = caixa_do_movel_no_teste(p, m);
        let (w, d, h) = (mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]);
        let mut esperadas = vec![w, h, d, d, h];
        esperadas.sort_by(f64::total_cmp);
        let mut obtidas = cotas_comprimentos(&v);
        obtidas.sort_by(f64::total_cmp);
        assert_eq!(obtidas.len(), esperadas.len(), "{partida:?}: {obtidas:?}");
        for (o, e) in obtidas.iter().zip(&esperadas) {
            assert!((o - e).abs() <= 1e-6, "{partida:?}: cota {o} contra {e}");
        }
        let inclinada = p
            .chapas_do_movel(m)
            .any(|(_, c)| !alinhada(&c.posicao.rotacao));
        if partida.trechos() == 1 && !partida.diagonal() && !inclinada {
            assert!(
                !v.avisos
                    .iter()
                    .any(|a| a.codigo == CodigoDeAviso::LinhaNaoOcultada),
                "{partida:?}: aviso de linha sem peça inclinada"
            );
        }
    }
}

#[test]
fn bancada_do_cad2d_e_a_caixa_da_cena_em_reto_e_em_l() {
    for (partida, placas) in [(PontoDePartida::Balcao, 1), (PontoDePartida::BalcaoEmL, 2)] {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let mut p = s.projeto().clone();
        let material = p.chapas_do_movel(m).next().unwrap().1.material;
        p.transacao("bancada", |tx| {
            tx.alterar(m, |mv: &mut Movel| {
                mv.bancada = Some(BancadaVisual {
                    material,
                    espessura_mm: 40.0,
                    avanco_frontal_mm: 20.0,
                });
            })
        })
        .unwrap();
        let (mn, mx) = caixa_do_movel_no_teste(&p, m);
        let cena = caixas_da_bancada_na_cena(&p, m);
        assert_eq!(cena.len(), placas, "{partida:?}: placas na cena");
        let v = gerar_detalhe_de_marcenaria(
            &p,
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista::default(),
        );
        let no_cad2d = retangulos_da_bancada(&v, mn, mx);
        assert_eq!(
            no_cad2d.len(),
            placas * QUADROS.len(),
            "{partida:?}: uma placa por quadro"
        );
        for q in QUADROS {
            let esperadas: Vec<[f64; 4]> = cena
                .iter()
                .map(|(a, b)| rect_da_caixa(q, *a, *b, mn, mx))
                .collect();
            let obtidas: Vec<[f64; 4]> = no_cad2d
                .iter()
                .filter(|(quadro, _)| *quadro == q)
                .map(|(_, r)| *r)
                .collect();
            assert_eq!(
                normaliza(obtidas),
                normaliza(esperadas),
                "{partida:?}: quadro {q:?} diferente da cena"
            );
        }
    }
}

/// Os segmentos de AX-CHAPA da vista (linhas e lados de polilinha).
fn segmentos_da_chapa(v: &Vista) -> Vec<Seg> {
    let mut saida = Vec::new();
    for e in &v.documento.modelo {
        if e.comuns.camada != camadas::CHAPA {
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

/// Os segmentos que ficam no quadro lateral: as duas pontas com h a partir da largura do móvel
/// mais a folga (a lateral esquerda, à direita da frontal).
fn do_quadro_lateral(segs: &[Seg], mn: [f64; 3], mx: [f64; 3]) -> Vec<Seg> {
    let limite = (mx[0] - mn[0]) + folga() - 1e-6;
    segs.iter()
        .copied()
        .filter(|(a, b)| a.0 >= limite && b.0 >= limite)
        .collect()
}

/// Os segmentos em µm (ponta menor primeiro), ordenados: a comparação é de conjuntos com repetição.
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

#[test]
fn fundo_nao_aparece_no_quadro_lateral_nos_retos_sem_peca_inclinada() {
    // Nos pontos retos (um trecho, sem diagonal) o fundo encaixado no rasgo fica atrás de tudo: o
    // quadro lateral sai igual com e sem a chapa de fundo.
    let mut com_fundo = 0;
    for partida in PontoDePartida::TODOS {
        if partida.trechos() != 1 || partida.diagonal() {
            continue;
        }
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto().clone();
        let fundos: Vec<Id<Chapa>> = p
            .chapas_do_movel(m)
            .filter(|(_, c)| c.papel == Papel::Fundo)
            .map(|(id, _)| id)
            .collect();
        if fundos.is_empty() {
            continue;
        }
        com_fundo += 1;
        let mut sem = p.clone();
        sem.transacao("tirar os fundos", |tx| {
            for id in &fundos {
                tx.remover(*id)?;
            }
            Ok(())
        })
        .expect("tirar os fundos");
        let (mn, mx) = caixa_do_movel_no_teste(&p, m);
        let com_segs = segmentos_da_chapa(&gerar_detalhe_de_marcenaria(
            &p,
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista::default(),
        ));
        let sem_segs = segmentos_da_chapa(&gerar_detalhe_de_marcenaria(
            &sem,
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista::default(),
        ));
        let lateral_com = do_quadro_lateral(&com_segs, mn, mx);
        let lateral_sem = do_quadro_lateral(&sem_segs, mn, mx);
        assert!(!lateral_com.is_empty(), "{partida:?}: quadro lateral vazio");
        assert_eq!(
            em_micrometros(&lateral_com),
            em_micrometros(&lateral_sem),
            "{partida:?}: o fundo apareceu no quadro lateral"
        );
    }
    assert!(com_fundo >= 8, "pontos com fundo: {com_fundo}");
}

/// Os segmentos de `a` que não estão em `b` (em µm, com repetição).
fn a_mais(a: &[Seg], b: &[Seg]) -> Vec<[i64; 4]> {
    let mut resto = em_micrometros(b);
    let mut saida = em_micrometros(a);
    saida.retain(|s| match resto.iter().position(|r| r == s) {
        Some(k) => {
            resto.remove(k);
            false
        }
        None => true,
    });
    saida
}

#[test]
fn nos_diagonais_o_fundo_nao_risca_a_base_o_tampo_nem_a_prateleira() {
    // A porta do diagonal é inclinada e não tapa, então a borda do fundo do 2º trecho aparece no
    // quadro lateral, mas só nos vãos: some onde passa atrás da base, do tampo e das prateleiras,
    // que ali são chanfrados e tapam só com o pedaço da frente.
    for partida in PontoDePartida::TODOS {
        if !partida.diagonal() {
            continue;
        }
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto().clone();
        let chapas: Vec<(Id<Chapa>, Chapa)> = p
            .chapas_do_movel(m)
            .map(|(id, c)| (id, c.clone()))
            .collect();
        let mut sem = p.clone();
        sem.transacao("tirar os fundos", |tx| {
            for (id, _) in chapas.iter().filter(|(_, c)| c.papel == Papel::Fundo) {
                tx.remover(*id)?;
            }
            Ok(())
        })
        .expect("tirar os fundos");
        let (mn, mx) = caixa_do_movel_no_teste(&p, m);
        let lateral = |p: &Projeto| {
            let v = gerar_detalhe_de_marcenaria(
                p,
                m,
                ConteudoDaMarcenaria::Externa,
                &ParametrosVista::default(),
            );
            do_quadro_lateral(&segmentos_da_chapa(&v), mn, mx)
        };
        let (com, sem) = (lateral(&p), lateral(&sem));
        assert_eq!(a_mais(&sem, &com), Vec::<[i64; 4]>::new(), "{partida:?}");
        let do_fundo = a_mais(&com, &sem);
        assert!(!do_fundo.is_empty(), "{partida:?}: a borda do fundo sumiu");
        let faixas: Vec<(f64, f64)> = chapas
            .iter()
            .filter(|(_, c)| {
                matches!(
                    c.papel,
                    Papel::Base | Papel::Tampo | Papel::PrateleiraRegulavel
                )
            })
            .map(|(_, c)| caixa_da_chapa(c))
            .map(|(a, b)| (a[2] - mn[2], b[2] - mn[2]))
            .collect();
        for [h0, v0, h1, v1] in do_fundo.iter().map(|s| s.map(|v| v as f64 / 1000.0)) {
            assert_eq!(h0, h1, "{partida:?}: linha do fundo que não é a borda dele");
            for (z0, z1) in &faixas {
                assert!(
                    v1 <= z0 + 0.01 || v0 >= z1 - 0.01,
                    "{partida:?}: o fundo risca a peça de {z0} a {z1}: de {v0} a {v1}"
                );
            }
        }
    }
}

#[test]
fn prateleira_do_canto_com_porta_em_l_some_atras_das_duas_folhas() {
    // A aba da prateleira em L vem 321 mm (231 no aéreo) à frente da folha de A. Só a aba: o resto
    // está atrás da folha e some. A folha de A é a que fica de frente (y de -18 a 0); a de B, a de
    // lado. A prateleira aparece de verdade na folga entre as duas.
    for (partida, prateleiras) in [
        (PontoDePartida::BalcaoDeCantoPortaEmL, 1),
        (PontoDePartida::AereoDeCantoPortaEmL, 2),
    ] {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        let (mn, mx) = caixa_do_movel_no_teste(p, m);
        let caixas = |papel: Papel| -> Vec<([f64; 3], [f64; 3])> {
            p.chapas_do_movel(m)
                .filter(|(_, c)| c.papel == papel)
                .map(|(_, c)| caixa_da_chapa(c))
                .collect()
        };
        let folhas = caixas(Papel::Porta);
        let de_frente = |f: &&([f64; 3], [f64; 3])| f.1[1] - f.0[1] < 20.0;
        let a = folhas.iter().find(de_frente).expect("folha de A");
        let b = folhas.iter().find(|f| !de_frente(f)).expect("folha de B");
        let v = gerar_detalhe_de_marcenaria(
            p,
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista::default(),
        );
        let segs = segmentos_da_chapa(&v);
        let achadas = caixas(Papel::PrateleiraRegulavel);
        assert_eq!(achadas.len(), prateleiras, "{partida:?}");
        for prat in &achadas {
            // As linhas com as duas pontas na altura da prateleira que passam entre `h0` e `h1`.
            let entre = |h0: f64, h1: f64| -> Vec<Seg> {
                let na_altura =
                    |v: f64| (prat.0[2] - 0.01..=prat.1[2] + 0.01).contains(&(v + mn[2]));
                segs.iter()
                    .copied()
                    .filter(|(i, f)| na_altura(i.1) && na_altura(f.1))
                    .filter(|(i, f)| i.0.min(f.0) < h1 - 0.01 && i.0.max(f.0) > h0 + 0.01)
                    .collect()
            };
            for (quadro, folha) in [(Quadro::Frontal, a), (Quadro::Lateral, b)] {
                let [h0, _, h1, _] = rect_da_caixa(quadro, folha.0, folha.1, mn, mx);
                let riscos = entre(h0, h1);
                assert!(
                    riscos.is_empty(),
                    "{partida:?}, {quadro:?}: a prateleira risca a folha: {riscos:?}"
                );
            }
            let folga = entre(a.1[0] - mn[0], b.0[0] - mn[0]);
            assert_eq!(folga.len(), 2, "{partida:?}: na folga: {folga:?}");
        }
    }
}

#[test]
fn ids_das_entidades_sao_unicos_em_todos_os_pontos() {
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let v = gerar_detalhe_de_marcenaria(
            s.projeto(),
            m,
            ConteudoDaMarcenaria::Externa,
            &ParametrosVista::default(),
        );
        let mut vistos = BTreeSet::new();
        for e in &v.documento.modelo {
            assert!(
                vistos.insert(e.id.uuid()),
                "{partida:?}: id repetido {:?}",
                e.id.uuid()
            );
        }
    }
}
