//! Balões com o número da peça nas vistas de marcenaria, com o motor (D8, M4b): para todos os pontos de
//! partida, trechos e escalas 1:10, 1:20 e 1:25, cada balão tem o número da chapa dele, uma vez por vista,
//! e o balão da peça cai numa parte visível dela. A tabela de lugar e sem lugar sai com `--nocapture`.

use std::collections::BTreeSet;

use cad2d::vistas::rotulos::caixa_girada;
use cad2d::vistas::{
    CodigoDeAviso, ParametrosVista, Vista, camadas, gerar_detalhe_de_marcenaria, para_svg,
};
use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, ConteudoDaMarcenaria, Forma2D, Id, ItemFerragem, Material, Medida, Movel, Projeto,
    RegraFuracao, TipoMaterial,
};

/// Tolerância para comparar coordenadas de desenho (mm).
const TOL: f64 = 1e-6;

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

/// Onde um ponto do móvel cai no quadro, na conta do detalhe (frontal, superior, lateral esquerda).
fn no_quadro(q: Quadro, [x, y, z]: [f64; 3], mn: [f64; 3], mx: [f64; 3], folga: f64) -> (f64, f64) {
    let (w, d) = (mx[0] - mn[0], mx[1] - mn[1]);
    match q {
        Quadro::Frontal => (x - mn[0], z - mn[2]),
        Quadro::Superior => (x - mn[0], (y - mn[1]) - folga - d),
        Quadro::Lateral => (w + folga + (mx[1] - y), z - mn[2]),
    }
}

/// O retângulo `[h0, v0, h1, v1]` de uma caixa no quadro (a projeção de uma caixa é um retângulo).
fn rect_da_caixa(
    q: Quadro,
    a: [f64; 3],
    b: [f64; 3],
    mn: [f64; 3],
    mx: [f64; 3],
    folga: f64,
) -> [f64; 4] {
    let mut r = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for x in [a[0], b[0]] {
        for y in [a[1], b[1]] {
            for z in [a[2], b[2]] {
                let (h, v) = no_quadro(q, [x, y, z], mn, mx, folga);
                r = [r[0].min(h), r[1].min(v), r[2].max(h), r[3].max(v)];
            }
        }
    }
    r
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

/// Escalas do teste (denominadores): a faixa 1:10 a 1:25 e as do modelo.
const ESCALAS: [f64; 3] = [10.0, 20.0, 25.0];

/// Os balões de uma vista: texto e centro das entidades de texto que são um número ou "?".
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

/// Os balões de uma vista com a chapa de cada um (pela `origens`): texto, centro e uuid da chapa.
fn baloes_com_chapa(v: &Vista) -> Vec<(String, (f64, f64), modelo::Uuid)> {
    v.origens
        .iter()
        .filter_map(|(id, uuid)| {
            v.documento
                .modelo
                .iter()
                .find(|e| e.id == *id)
                .and_then(|e| match &e.forma {
                    Forma2D::Texto(t) => Some((t.valor.clone(), (t.posicao.x, t.posicao.y), *uuid)),
                    _ => None,
                })
        })
        .collect()
}

/// As chamadas de uma vista: segmentos da camada de texto, de (início, fim).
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

/// Meias dimensões do balão de um texto, em mm de papel: "?" 3,6; até dois dígitos 3; mais, 3 + (n - 2).
fn meias(texto: &str) -> (f64, f64) {
    if texto == "?" {
        return (3.6, 3.6);
    }
    let n = texto.len();
    let a = if n <= 2 { 3.0 } else { 3.0 + (n - 2) as f64 };
    (a, 3.0)
}

/// A distância, com sinal (negativa por dentro), de `p` ao contorno do balão de `texto` centrado em `c`:
/// uma cápsula de meias `a` e `b` (mm do modelo, `esc` vezes as de papel). Zero na borda.
fn distancia_ao_contorno(p: (f64, f64), c: (f64, f64), texto: &str, esc: f64) -> f64 {
    let (a, b) = meias(texto);
    let (a, b) = (a * esc, b * esc);
    let h = a - b;
    let qx = (p.0 - c.0).clamp(-h, h);
    (((p.0 - c.0) - qx).powi(2) + (p.1 - c.1).powi(2)).sqrt() - b
}

/// A caixa de um balão no documento: as meias mais 0,5 mm de papel de folga (a do motor).
fn caixa_do_balao(texto: &str, centro: (f64, f64), esc: f64) -> [f64; 4] {
    let (a, b) = meias(texto);
    let (a, b) = ((a + 0.5) * esc, (b + 0.5) * esc);
    [centro.0 - a, centro.1 - b, centro.0 + a, centro.1 + b]
}

/// Se duas caixas se sobrepõem por área (encostar não conta).
fn sobrepoe(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// As caixas dos textos de um documento, com a folga de 1 mm de papel (as que o balão não pode tocar).
/// Como o motor: os textos das entidades e os textos dos blocos das cotas.
fn textos_do_documento(doc: &modelo::Documento2D, esc: f64) -> Vec<[f64; 4]> {
    let folga = 1.0 * esc;
    let mut saida = Vec::new();
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Texto(t) => saida.push(caixa_girada(
                (t.posicao.x, t.posicao.y),
                &t.valor,
                t.altura,
                folga,
                t.rotacao,
            )),
            Forma2D::Cota(cota) => {
                let bloco = doc
                    .blocos
                    .iter()
                    .find(|b| b.nome.eq_ignore_ascii_case(&cota.nome_bloco));
                for ent in bloco.map(|b| b.entidades.as_slice()).unwrap_or(&[]) {
                    match &ent.forma {
                        Forma2D::Texto(t) => saida.push(caixa_girada(
                            (t.posicao.x, t.posicao.y),
                            &t.valor,
                            t.altura,
                            folga,
                            t.rotacao,
                        )),
                        Forma2D::TextoMultilinha(t) => saida.push(caixa_girada(
                            (t.posicao.x, t.posicao.y),
                            &t.valor,
                            t.altura,
                            folga,
                            t.rotacao,
                        )),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    saida
}

/// Quantas peças ficaram sem lugar livre, pelo aviso (a lista e o "e mais N").
fn sem_lugar(v: &Vista) -> usize {
    v.avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
        .map(|a| {
            let depois = a.mensagem.split(": ").nth(1).unwrap_or("");
            let lista = depois.trim_end_matches('.');
            match lista.split(" e mais ").collect::<Vec<_>>().as_slice() {
                [nomes, mais] => nomes.split(", ").count() + mais.parse::<usize>().unwrap_or(0),
                _ => lista.split(", ").count(),
            }
        })
        .sum()
}

/// As vistas de um móvel: a externa, e por trecho a interna e o corte (na posição padrão).
fn vistas(p: &Projeto, m: Id<Movel>, partida: PontoDePartida, esc: f64) -> Vec<(String, Vista)> {
    vistas_com(p, m, partida, esc, true)
}

/// As mesmas vistas, com ou sem balões (`com_baloes`): a sem balões é o desenho de base, para conferir os
/// textos que o balão não pode tocar.
fn vistas_com(
    p: &Projeto,
    m: Id<Movel>,
    partida: PontoDePartida,
    esc: f64,
    com_baloes: bool,
) -> Vec<(String, Vista)> {
    let par = ParametrosVista {
        escala: esc,
        baloes: com_baloes,
        ..ParametrosVista::default()
    };
    let mut saida = vec![(
        "externa".to_owned(),
        gerar_detalhe_de_marcenaria(p, m, ConteudoDaMarcenaria::Externa, &par),
    )];
    for t in 0..partida.trechos() {
        let trecho = t as u8;
        saida.push((
            format!("interna {t}"),
            gerar_detalhe_de_marcenaria(p, m, ConteudoDaMarcenaria::Interna { trecho }, &par),
        ));
        saida.push((
            format!("corte {t}"),
            gerar_detalhe_de_marcenaria(
                p,
                m,
                ConteudoDaMarcenaria::Corte {
                    trecho,
                    posicao: None,
                },
                &par,
            ),
        ));
    }
    saida
}

/// O número esperado do texto de um balão: o da chapa, e "?" para a peça sem número.
fn texto_esperado(numero: u32) -> String {
    if numero == 0 {
        "?".to_owned()
    } else {
        numero.to_string()
    }
}

#[test]
fn todo_balao_tem_o_numero_da_chapa_e_cada_peca_so_um_por_vista() {
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        let numero_de: std::collections::BTreeMap<modelo::Uuid, u32> = p
            .chapas_do_movel(m)
            .map(|(id, c)| (id.uuid(), c.numero))
            .collect();
        for esc in ESCALAS {
            for (nome, v) in vistas(p, m, partida, esc) {
                let textos = baloes(&v);
                assert_eq!(
                    textos.len(),
                    v.origens.len(),
                    "{partida:?} {nome} 1:{esc}: balões sem origem"
                );
                let mut vistas_as_chapas = BTreeSet::new();
                for (id, uuid) in &v.origens {
                    assert!(
                        vistas_as_chapas.insert(*uuid),
                        "{partida:?} {nome} 1:{esc}: uma peça com dois balões"
                    );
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
                    let numero = numero_de.get(uuid).copied().expect("chapa do móvel");
                    assert_eq!(
                        texto,
                        texto_esperado(numero),
                        "{partida:?} {nome} 1:{esc}: balão de outra peça"
                    );
                }
            }
        }
    }
}

/// Os números de balão que o aviso de sem lugar nomeia, na forma do texto do balão ("?" para o zero). `None`
/// se o aviso diz "e mais N": então ele não nomeia todas e a conferência não sabe quais peças pular.
fn numeros_sem_lugar(v: &Vista) -> Option<BTreeSet<String>> {
    let mut saida = BTreeSet::new();
    for a in v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
    {
        let depois = a.mensagem.split(": ").nth(1).unwrap_or("");
        let lista = depois.trim_end_matches('.');
        if lista.contains(" e mais ") {
            return None;
        }
        saida.extend(lista.split(", ").map(str::to_owned));
    }
    Some(saida)
}

/// O trecho de uma chapa (o da chave dela; zero se não tem chave).
fn trecho_da_chapa(c: &Chapa) -> u8 {
    c.chave().map_or(0, |k| k.trecho)
}

/// A caixa de uma chapa no sistema do trecho `t` (o da interna e o do corte): a inversa da transformação do
/// trecho na receita do móvel. Sem receita, a própria caixa do móvel. Caixas alinhadas: min e max por eixo.
fn caixa_no_trecho(p: &modelo::Projeto, m: Id<Movel>, t: u8, c: &Chapa) -> ([f64; 3], [f64; 3]) {
    let (a, b) = caixa_da_chapa(c);
    match p.obter(m).and_then(|mv| mv.receita.as_ref()) {
        None => (a, b),
        Some(r) => {
            let inv = r.transformacao_do_trecho(usize::from(t)).inversa();
            let (ta, tb) = (inv.aplicar(a), inv.aplicar(b));
            let mn = [0, 1, 2].map(|k| ta[k].min(tb[k]));
            let mx = [0, 1, 2].map(|k| ta[k].max(tb[k]));
            (mn, mx)
        }
    }
}

/// As chapas de um trecho que a vista desenha, no sistema do trecho: (caixa, uuid). A interna deixa as frentes
/// de fora (`com_frentes` falso); o corte as tem (`com_frentes` verdadeiro), porque as corta e leva balão.
fn pecas_do_trecho_na_vista(
    p: &modelo::Projeto,
    m: Id<Movel>,
    t: u8,
    com_frentes: bool,
) -> Vec<([f64; 3], [f64; 3], modelo::Uuid)> {
    p.chapas_do_movel(m)
        .filter(|(_, c)| {
            alinhada(&c.posicao.rotacao)
                && trecho_da_chapa(c) == t
                && (com_frentes || !e_frente_de_vista(c))
        })
        .map(|(id, c)| {
            let (a, b) = caixa_no_trecho(p, m, t, c);
            (a, b, id.uuid())
        })
        .collect()
}

/// Se a chapa é porta ou frente de gaveta. A interna não as desenha (são frentes, não entram na vista interna); o
/// corte as corta e tem balão para cada uma.
fn e_frente_de_vista(c: &Chapa) -> bool {
    matches!(
        c.papel,
        modelo::Papel::Porta
            | modelo::Papel::PortaCorrer
            | modelo::Papel::FrenteGaveta
            | modelo::Papel::FrenteFixa
    )
}

#[test]
fn toda_cortada_alinhada_tem_balao_no_corte_em_todo_trecho_menos_as_do_aviso() {
    // A vista pula só quando passa do limite de balões. Sem lugar, pula só as peças que o aviso nomeia.
    let mut conferidas = 0usize;
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for esc in ESCALAS {
            for trecho in 0..partida.trechos() {
                // O plano passa pelo meio do trecho (fora dele, o aviso diz que o corte não o desenha).
                let do_trecho = pecas_do_trecho_na_vista(p, m, trecho as u8, true);
                let xs: Vec<f64> = do_trecho
                    .iter()
                    .flat_map(|(a, b, _)| [a[0], b[0]])
                    .collect();
                let (Some(lo), Some(hi)) = (
                    xs.iter().copied().reduce(f64::min),
                    xs.iter().copied().reduce(f64::max),
                ) else {
                    continue;
                };
                let plano = (lo + hi) / 2.0;
                let par = ParametrosVista {
                    escala: esc,
                    baloes: true,
                    ..ParametrosVista::default()
                };
                let v = gerar_detalhe_de_marcenaria(
                    p,
                    m,
                    ConteudoDaMarcenaria::Corte {
                        trecho: trecho as u8,
                        posicao: Some(Medida::de_mm(plano).expect("medida")),
                    },
                    &par,
                );
                if v.avisos
                    .iter()
                    .any(|a| a.codigo == CodigoDeAviso::LimiteDeTrabalho)
                {
                    continue;
                }
                let sem = numeros_sem_lugar(&v).expect("o aviso lista todas as peças sem lugar");
                let com_balao: BTreeSet<modelo::Uuid> = v.origens.values().copied().collect();
                for (a, b, uuid) in &do_trecho {
                    let c = p
                        .chapas_do_movel(m)
                        .find(|(id, _)| id.uuid() == *uuid)
                        .map(|(_, c)| c)
                        .expect("chapa do trecho");
                    if a[0] < plano - TOL && plano + TOL < b[0] {
                        if sem.contains(&texto_esperado(c.numero)) {
                            continue;
                        }
                        assert!(
                            com_balao.contains(uuid),
                            "{partida:?} 1:{esc} trecho {trecho}: cortada {:?} sem balão no corte; avisos {:?}",
                            c.papel,
                            v.avisos
                                .iter()
                                .map(|a| a.mensagem.clone())
                                .collect::<Vec<_>>()
                        );
                    }
                }
                conferidas += 1;
            }
        }
    }
    assert!(
        conferidas >= 100,
        "só {conferidas} vistas de corte conferidas"
    );
}

/// Se a caixa de uma peça, projetada num quadro, tem a `a` dentro (fronteira conta).
fn dentro(r: &[f64; 4], a: (f64, f64)) -> bool {
    r[0] - TOL <= a.0 && a.0 <= r[2] + TOL && r[1] - TOL <= a.1 && a.1 <= r[3] + TOL
}

/// A profundidade (menor é mais perto de quem olha) de uma caixa de peça, em cada quadro da externa.
fn profundidade_min_max(q: Quadro, a: [f64; 3], b: [f64; 3]) -> (f64, f64) {
    let (lo, hi) = match q {
        Quadro::Frontal => (a[1], b[1]),
        Quadro::Superior => (-b[2], -a[2]),
        Quadro::Lateral => (a[0], b[0]),
    };
    (lo, hi)
}

/// Caixa (mínimo, máximo) de uma peça com o id dela.
type CaixaComDono = ([f64; 3], [f64; 3], modelo::Uuid);

/// Confere as âncoras de uma vista: cada balão que não está no aviso de sem lugar tem a âncora dentro da
/// projeção da própria peça num quadro, e não atrás de outra peça de `atras` que está inteira à frente dela.
/// `quadros`, `mn` e `mx`, `folga`: o sistema da vista (o do móvel, na externa; o do trecho, na interna e no
/// corte, com caixa zerada). `exigir_peca`: o balão sem peça em `todas` é falha (o corte); senão, pula.
/// Devolve quantos balões foram conferidos.
#[allow(clippy::too_many_arguments)]
fn conferir_ancoras(
    v: &Vista,
    rotulo: &str,
    esc: f64,
    quadros: &[Quadro],
    (mn, mx, folga): ([f64; 3], [f64; 3], f64),
    (todas, atras): (&[CaixaComDono], &[CaixaComDono]),
    sem: &BTreeSet<String>,
    exigir_peca: bool,
) -> usize {
    let cham = chamadas(v);
    let mut conferidos = 0;
    for (texto, centro, uuid) in baloes_com_chapa(v) {
        if sem.contains(&texto) {
            continue;
        }
        let Some((a, b, _)) = todas.iter().find(|(_, _, u)| *u == uuid) else {
            assert!(
                !exigir_peca,
                "{rotulo} 1:{esc}: balão {texto} sem peça correspondente na vista"
            );
            continue;
        };
        // Pelo contorno: as chamadas que começam na borda deste balão (uma só, se tem).
        let na_borda: Vec<_> = cham
            .iter()
            .filter(|(ini, _)| distancia_ao_contorno(*ini, centro, &texto, esc).abs() <= 1e-6)
            .collect();
        assert!(
            na_borda.len() <= 1,
            "{rotulo} 1:{esc}: {texto}: {na_borda:?}"
        );
        let ancora = na_borda.first().map_or(centro, |(_, fim)| *fim);
        let ok = quadros.iter().any(|q| {
            let r = rect_da_caixa(*q, *a, *b, mn, mx, folga);
            if !dentro(&r, ancora) {
                return false;
            }
            let (lo, _) = profundidade_min_max(*q, *a, *b);
            // Atrás de outra peça que esteja inteira à frente dela neste quadro?
            !atras.iter().any(|(oa, ob, ou)| {
                *ou != uuid && {
                    let ro = rect_da_caixa(*q, *oa, *ob, mn, mx, folga);
                    let (_, ohi) = profundidade_min_max(*q, *oa, *ob);
                    dentro(&ro, ancora) && ohi <= lo + TOL
                }
            })
        });
        assert!(
            ok,
            "{rotulo} 1:{esc}: {texto}: âncora {ancora:?} fora da peça"
        );
        conferidos += 1;
    }
    conferidos
}

#[test]
fn a_ancora_do_balao_cai_na_silhueta_visivel_da_propria_peca() {
    // A âncora é a ponta da chamada, ou o centro do balão quando não há chamada. O par balão e chamada
    // acha-se pela geometria: a chamada começa na borda do balão (distância zero ao contorno) e é o único
    // segmento que começa ali. A âncora tem de cair na projeção da peça DAQUELE número, e não pode estar
    // atrás de outra peça (do móvel na externa; do trecho na interna e no corte) que esteja inteira à frente.
    // Vale para a externa, a interna e o corte de cada trecho. Sem lugar: pula só as peças do aviso.
    let mut conferidos = 0usize;
    let mut vistas_conferidas = 0usize;
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        let (mn, mx) = caixa_do_movel_no_teste(p, m);
        let todas: Vec<([f64; 3], [f64; 3], modelo::Uuid)> = p
            .chapas_do_movel(m)
            .filter(|(_, c)| alinhada(&c.posicao.rotacao))
            .map(|(id, c)| {
                let (a, b) = caixa_da_chapa(c);
                (a, b, id.uuid())
            })
            .collect();
        for esc in ESCALAS {
            let par = ParametrosVista {
                escala: esc,
                baloes: true,
                ..ParametrosVista::default()
            };
            let externa = gerar_detalhe_de_marcenaria(p, m, ConteudoDaMarcenaria::Externa, &par);
            if let Some(sem) = numeros_sem_lugar(&externa) {
                conferidos += conferir_ancoras(
                    &externa,
                    &format!("{partida:?} externa"),
                    esc,
                    &QUADROS,
                    (mn, mx, 12.0 * esc),
                    (&todas, &todas),
                    &sem,
                    false,
                );
                vistas_conferidas += 1;
            }
            for trecho in 0..partida.trechos() {
                let do_trecho = pecas_do_trecho_na_vista(p, m, trecho as u8, false);
                let do_trecho_corte = pecas_do_trecho_na_vista(p, m, trecho as u8, true);
                let zero = [0.0; 3];
                let interna = gerar_detalhe_de_marcenaria(
                    p,
                    m,
                    ConteudoDaMarcenaria::Interna {
                        trecho: trecho as u8,
                    },
                    &par,
                );
                if let Some(sem) = numeros_sem_lugar(&interna) {
                    conferidos += conferir_ancoras(
                        &interna,
                        &format!("{partida:?} interna trecho {trecho}"),
                        esc,
                        &[Quadro::Frontal],
                        (zero, zero, 0.0),
                        (&do_trecho, &do_trecho),
                        &sem,
                        false,
                    );
                    vistas_conferidas += 1;
                }
                let corte = gerar_detalhe_de_marcenaria(
                    p,
                    m,
                    ConteudoDaMarcenaria::Corte {
                        trecho: trecho as u8,
                        posicao: None,
                    },
                    &par,
                );
                if let Some(sem) = numeros_sem_lugar(&corte) {
                    // No corte nada tapa: o que está à frente do plano já foi cortado fora.
                    conferidos += conferir_ancoras(
                        &corte,
                        &format!("{partida:?} corte trecho {trecho}"),
                        esc,
                        &[Quadro::Lateral],
                        (zero, zero, 0.0),
                        (&do_trecho_corte, &[]),
                        &sem,
                        true,
                    );
                    vistas_conferidas += 1;
                }
            }
        }
    }
    assert!(
        vistas_conferidas >= 100,
        "só {vistas_conferidas} vistas conferidas"
    );
    assert!(conferidos > 0);
}

/// Se o segmento `a`-`b` corta o interior da caixa (encostar na borda não é tocar).
fn segmento_corta(a: (f64, f64), b: (f64, f64), c: &[f64; 4]) -> bool {
    let d = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, dd, lo, hi) in [(a.0, d.0, c[0], c[2]), (a.1, d.1, c[1], c[3])] {
        if dd == 0.0 {
            if !(lo < p && p < hi) {
                return false;
            }
        } else {
            let (ta, tb) = ((lo - p) / dd, (hi - p) / dd);
            let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
            t0 = t0.max(ta);
            t1 = t1.min(tb);
        }
    }
    t1 - t0 > 1e-9
}

/// Se dois segmentos se cruzam ou se tocam (colinear conta).
fn segmentos_se_cruzam(a: ((f64, f64), (f64, f64)), b: ((f64, f64), (f64, f64))) -> bool {
    let orient = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (o1, o2) = (orient(a.0, a.1, b.0), orient(a.0, a.1, b.1));
    let (o3, o4) = (orient(b.0, b.1, a.0), orient(b.0, b.1, a.1));
    o1 * o2 <= 0.0 && o3 * o4 <= 0.0
}

/// Os textos de um documento com o centro (só os de entidade de texto; os das cotas não têm centro) e a
/// caixa com a folga de 1 mm de papel: as que uma chamada não pode cruzar.
/// Um texto com o centro (se é de entidade de texto) e a caixa com a folga.
type TextoComCentro = (Option<(f64, f64)>, [f64; 4]);

fn textos_com_centro(doc: &modelo::Documento2D, esc: f64) -> Vec<TextoComCentro> {
    let folga = 1.0 * esc;
    let mut saida = Vec::new();
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Texto(t) => saida.push((
                Some((t.posicao.x, t.posicao.y)),
                caixa_girada(
                    (t.posicao.x, t.posicao.y),
                    &t.valor,
                    t.altura,
                    folga,
                    t.rotacao,
                ),
            )),
            Forma2D::Cota(cota) => {
                let bloco = doc
                    .blocos
                    .iter()
                    .find(|b| b.nome.eq_ignore_ascii_case(&cota.nome_bloco));
                for ent in bloco.map(|b| b.entidades.as_slice()).unwrap_or(&[]) {
                    if let Forma2D::Texto(t) = &ent.forma {
                        saida.push((
                            None,
                            caixa_girada(
                                (t.posicao.x, t.posicao.y),
                                &t.valor,
                                t.altura,
                                folga,
                                t.rotacao,
                            ),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    saida
}

#[test]
fn nenhuma_chamada_cruza_texto_balao_de_outra_peca_nem_outra_chamada() {
    // Em toda vista (todo ponto de partida, escala, trecho e as três vistas): a chamada não corta texto, nem
    // a caixa de balão de outra peça, nem outra chamada. A chamada começa na borda do próprio balão, então
    // o balão dela (o mais perto do início) não conta. Conta feita aqui, sem a conta do motor.
    let mut conferidas = 0usize;
    let mut chamadas_vistas = 0usize;
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for esc in ESCALAS {
            for (nome, v) in vistas(p, m, partida, esc) {
                let sem = numeros_sem_lugar(&v).expect("o aviso lista todas as peças sem lugar");
                let bal = baloes(&v);
                let cham = chamadas(&v);
                chamadas_vistas += cham.len();
                let textos = textos_com_centro(&v.documento, esc);
                let centros_sem: Vec<(f64, f64)> = bal
                    .iter()
                    .filter(|(t, _)| sem.contains(t))
                    .map(|(_, c)| *c)
                    .collect();
                for (ini, fim) in &cham {
                    // O dono é o balão cujo contorno contém a ponta de partida (a chamada começa na borda).
                    let dono = bal
                        .iter()
                        .find(|(t, c)| distancia_ao_contorno(*ini, *c, t, esc).abs() <= 1e-6)
                        .map(|(_, c)| *c);
                    for (t, c) in &bal {
                        // O balão sem lugar fica sobre a peça, como o aviso diz: não é cruzamento a acusar.
                        if Some(*c) == dono || sem.contains(t) {
                            continue;
                        }
                        let caixa = caixa_do_balao(t, *c, esc);
                        assert!(
                            !segmento_corta(*ini, *fim, &caixa),
                            "{partida:?} 1:{esc} {nome}: chamada {ini:?}-{fim:?} corta o balão {t}"
                        );
                    }
                    for (centro, caixa) in &textos {
                        if let Some(c) = centro
                            && (Some(*c) == dono || centros_sem.contains(c))
                        {
                            continue;
                        }
                        assert!(
                            !segmento_corta(*ini, *fim, caixa),
                            "{partida:?} 1:{esc} {nome}: chamada {ini:?}-{fim:?} corta um texto"
                        );
                    }
                    for outra in &cham {
                        if outra == &(*ini, *fim) {
                            continue;
                        }
                        assert!(
                            !segmentos_se_cruzam((*ini, *fim), *outra),
                            "{partida:?} 1:{esc} {nome}: chamada cruza outra chamada"
                        );
                    }
                }
                conferidas += 1;
            }
        }
    }
    assert!(conferidas >= 100, "só {conferidas} vistas conferidas");
    assert!(chamadas_vistas > 0, "nenhuma chamada no conjunto");
}

#[test]
fn gaveteiro_a_1_20_nenhum_balao_fica_sobre_outro() {
    // O corte do gaveteiro a 1:20 é o caso que tinha 9 e 18 um sobre o outro. Nenhuma vista dele tem balão
    // tocando outro (encostar não conta).
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &catalogo())
        .unwrap();
    let p = s.projeto();
    for (nome, v) in vistas(p, m, PontoDePartida::Gaveteiro, 20.0) {
        assert!(
            !v.avisos
                .iter()
                .any(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar),
            "{nome}: sem lugar a 1:20"
        );
        let caixas: Vec<(String, [f64; 4])> = baloes(&v)
            .into_iter()
            .map(|(t, c)| {
                let caixa = caixa_do_balao(&t, c, 20.0);
                (t, caixa)
            })
            .collect();
        for (i, (ta, a)) in caixas.iter().enumerate() {
            for (tb, b) in &caixas[i + 1..] {
                assert!(!sobrepoe(a, b), "{nome}: balão {ta} sobre o balão {tb}");
            }
        }
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: só imprime uma tabela")]
fn tabela_de_lugar_e_sem_lugar_por_ponto_de_partida_e_escala() {
    println!("ponto de partida | escala | balões | com chamada | sem lugar");
    let mut total_20 = (0usize, 0usize);
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for esc in ESCALAS {
            let (mut bal, mut cham, mut sem) = (0usize, 0usize, 0usize);
            for (_, v) in vistas(p, m, partida, esc) {
                bal += baloes(&v).len();
                cham += v
                    .documento
                    .modelo
                    .iter()
                    .filter(|e| {
                        matches!(e.forma, Forma2D::Linha(_)) && e.comuns.camada == camadas::TEXTO
                    })
                    .count();
                sem += sem_lugar(&v);
            }
            println!("{partida:?} | 1:{esc} | {bal} | {cham} | {sem}");
            if esc == 20.0 {
                total_20.0 += bal;
                total_20.1 += sem;
            }
        }
    }
    if total_20.0 > 0 {
        let pct = 100.0 * total_20.1 as f64 / total_20.0 as f64;
        println!(
            "total a 1:20: {} sem lugar de {} ({pct:.2}%)",
            total_20.1, total_20.0
        );
    }
}

/// Desenhos para conferir (D8, M4b, seção 7): a externa, as internas e os cortes de quatro móveis a 1:20,
/// em SVG, em `/mnt/project-files/detalhamento-moveis/m4b/`. Roda à mão:
/// `cargo test -p editor --test marcenaria_baloes -- --ignored desenhos_para_conferir`.
#[test]
#[ignore]
fn desenhos_para_conferir() {
    let pasta = std::path::Path::new("/mnt/project-files/detalhamento-moveis/m4b");
    for (nome, partida) in [
        ("balcao", PontoDePartida::Balcao),
        ("torre", PontoDePartida::Torre),
        ("gaveteiro", PontoDePartida::Gaveteiro),
        ("balcao_em_l", PontoDePartida::BalcaoEmL),
    ] {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for (rotulo, mut v) in vistas(p, m, partida, 20.0) {
            let svg = para_svg(&mut v.documento, 20.0);
            let arquivo = pasta.join(format!("{nome}-{}.svg", rotulo.replace(' ', "-")));
            std::fs::write(&arquivo, svg).expect("grava o SVG");
        }
    }
}

#[test]
fn balao_nao_encosta_em_texto_a_menos_de_1_mm_de_papel() {
    // O texto ganha 1 mm de papel de folga: a caixa do balão (0,5 mm de papel de folga) não pode tocar essa
    // caixa. Só vale quando não há aviso de sem lugar (quem fica sem lugar sai sobre a peça).
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for esc in ESCALAS {
            let com = vistas_com(p, m, partida, esc, true);
            let sem = vistas_com(p, m, partida, esc, false);
            for ((nome, v), (_, base)) in com.iter().zip(&sem) {
                if v.avisos
                    .iter()
                    .any(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
                {
                    continue;
                }
                let textos = textos_do_documento(&base.documento, esc);
                for (t, c, _) in baloes_com_chapa(v) {
                    let cx = caixa_do_balao(&t, c, esc);
                    for tx in &textos {
                        assert!(
                            !sobrepoe(&cx, tx),
                            "{partida:?} {nome} 1:{esc}: balão {t} encosta em texto"
                        );
                    }
                }
            }
        }
    }
}

/// O contorno de um balão no documento, sem a folga: as meias (mm de papel) vezes a escala.
fn contorno_do_balao(texto: &str, centro: (f64, f64), esc: f64) -> [f64; 4] {
    let (a, b) = meias(texto);
    let (a, b) = (a * esc, b * esc);
    [centro.0 - a, centro.1 - b, centro.0 + a, centro.1 + b]
}

/// Os segmentos do móvel no desenho: linhas e lados de polilinha fora da camada de texto (lá ficam as
/// chamadas e os contornos dos balões). É o conjunto de segmentos que o motor vê.
fn segmentos_do_movel(doc: &modelo::Documento2D) -> Vec<((f64, f64), (f64, f64))> {
    let mut saida = Vec::new();
    for e in &doc.modelo {
        if e.comuns.camada == camadas::TEXTO {
            continue;
        }
        match &e.forma {
            Forma2D::Linha(l) => saida.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
                for w in pts.windows(2) {
                    saida.push((w[0], w[1]));
                }
                if pl.fechada && pts.len() > 2 {
                    saida.push((pts[pts.len() - 1], pts[0]));
                }
            }
            _ => {}
        }
    }
    saida
}

/// Os balões de fora de uma vista (com chamada: a chamada começa na borda do balão), com o texto e o centro.
fn baloes_de_fora(v: &Vista, esc: f64) -> Vec<(String, (f64, f64))> {
    let cham = chamadas(v);
    baloes(v)
        .into_iter()
        .filter(|(t, c)| {
            cham.iter()
                .any(|(ini, _)| distancia_ao_contorno(*ini, *c, t, esc).abs() <= 1e-6)
        })
        .collect()
}

#[test]
fn tabela_de_baloes_de_fora_que_tocam_segmento_do_movel() {
    // Medida, não asserção geral: um balão de fora "toca" segmento quando uma linha do móvel corta o interior
    // do contorno dele (sem a folga). O balão de dentro não conta.
    println!("ponto de partida | escala | de fora | de fora tocando segmento do movel");
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for esc in ESCALAS {
            let (mut fora, mut toca) = (0usize, 0usize);
            for (_, v) in vistas(p, m, partida, esc) {
                let segs = segmentos_do_movel(&v.documento);
                for (t, c) in baloes_de_fora(&v, esc) {
                    fora += 1;
                    let contorno = contorno_do_balao(&t, c, esc);
                    if segs.iter().any(|(a, b)| segmento_corta(*a, *b, &contorno)) {
                        toca += 1;
                    }
                }
            }
            println!("{partida:?} | 1:{esc} | {fora} | {toca}");
            // Depois das quatro passadas: o Gaveteiro a 1:20 tem no máximo o número medido (1 de 41).
            if matches!(partida, PontoDePartida::Gaveteiro) && esc == 20.0 {
                assert!(
                    toca <= 1,
                    "Gaveteiro 1:20: {toca} balões de fora tocam segmento (medido: 1)"
                );
            }
        }
    }
}

#[test]
fn nenhum_balao_sobre_outro_em_todo_ponto_de_partida_e_escala() {
    // Em toda vista de todo ponto de partida, escala, trecho e as três vistas, nenhum balão toca outro
    // (encostar não conta). Ficam de fora só os balões do aviso de sem lugar, que saem sobre a peça.
    let mut conferidas = 0usize;
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido(partida), &catalogo())
            .unwrap();
        let p = s.projeto();
        for esc in ESCALAS {
            for (nome, v) in vistas(p, m, partida, esc) {
                let sem = numeros_sem_lugar(&v).expect("o aviso lista todas as peças sem lugar");
                let caixas: Vec<(String, [f64; 4])> = baloes(&v)
                    .into_iter()
                    .filter(|(t, _)| !sem.contains(t))
                    .map(|(t, c)| {
                        let caixa = caixa_do_balao(&t, c, esc);
                        (t, caixa)
                    })
                    .collect();
                for (i, (ta, a)) in caixas.iter().enumerate() {
                    for (tb, b) in &caixas[i + 1..] {
                        assert!(
                            !sobrepoe(a, b),
                            "{partida:?} 1:{esc} {nome}: balão {ta} sobre o balão {tb}"
                        );
                    }
                }
                conferidas += 1;
            }
        }
    }
    assert!(conferidas >= 100, "só {conferidas} vistas conferidas");
}
