//! O desenho 3D das ferragens (`forma3d`): dobradiça, corrediça e puxador saem dos furos das
//! chapas, cabem na caixa de tolerância, e entradas hostis (medida absurda, furo apagado, chapa
//! girada, forma vinda de JSON) não dão pânico nem passam do limite de triângulos.

mod comum;

use chapas::forma3d::{
    DesenhoFerragem, DesenhosDasFerragens, Detalhe, TRIANGULOS_MAXIMOS, desenhar_ferragens,
};
use chapas::pontos_de_partida::{balcao, gaveteiro};
use chapas::{IdsSequenciais, recalcular_movel};
use comum::*;
use modelo::*;

/// Projeto com um balcão (par de portas, dobradiças e puxadores) já gerado.
fn projeto_balcao() -> Projeto {
    let mut p = projeto_com(Some(balcao(&materiais_partida(), &ferragens_partida())));
    recalcular(&mut p);
    p
}

/// Projeto com um gaveteiro (corrediças e puxadores nas frentes das gavetas) já gerado.
fn projeto_gaveteiro() -> Projeto {
    let r = gaveteiro(&materiais_partida(), &ferragens_partida(), id(CORREDICA));
    let mut p = projeto_com(Some(r));
    recalcular(&mut p);
    p
}

fn recalcular(p: &mut Projeto) {
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(p, id(MOVEL), &mut ids).expect("recalcular");
}

fn desenhos_do(p: &Projeto) -> DesenhosDasFerragens {
    desenhar_ferragens(p, Detalhe::Completo)
}

fn com_nome<'a>(d: &'a DesenhosDasFerragens, nome: &str) -> Vec<&'a DesenhoFerragem> {
    d.desenhos.iter().filter(|x| x.nome == nome).collect()
}

/// Todos os vértices são finitos e cada desenho tem no máximo o teto de triângulos (vezes o número
/// de ferragens do objeto: o grupo "Ferragens internas" junta várias).
fn confere_limites(d: &DesenhosDasFerragens) {
    for x in &d.desenhos {
        assert!(
            x.triangulos.len() <= TRIANGULOS_MAXIMOS * x.quantidade,
            "{}",
            x.nome
        );
        assert!(
            x.triangulos
                .iter()
                .flatten()
                .flatten()
                .all(|c| c.is_finite()),
            "{}: coordenada não finita",
            x.nome
        );
    }
}

fn produto(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn subtrai(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn soma(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn escala(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Furos de uma ferragem numa chapa: (face, x, y, diâmetro, profundidade), em mm e na chapa.
fn furos_da(chapa: &Chapa, ferragem: Id<FerragemAplicada>) -> Vec<(Face, f64, f64, f64, f64)> {
    chapa
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                profundidade,
                origem: OrigemUsinagem::Ferragem(f),
                ..
            } if *f == ferragem => Some((*face, x.mm(), y.mm(), diametro.mm(), profundidade.mm())),
            _ => None,
        })
        .collect()
}

/// A boca de um furo (o ponto na face) no sistema do móvel.
fn boca_no_movel(chapa: &Chapa, face: Face, x: f64, y: f64) -> [f64; 3] {
    let d = chapa.dimensoes();
    let local = face.ponto_local(
        d,
        Medida::de_mm(x).unwrap(),
        Medida::de_mm(y).unwrap(),
        Medida::ZERO,
    );
    chapa.posicao.aplicar(local.em_mm())
}

/// O quanto cada face da peça sai para fora, no sistema do móvel (unitário).
fn saida_no_movel(chapa: &Chapa, face: Face) -> [f64; 3] {
    let d = face.direcao_para_dentro();
    let para_dentro =
        chapa
            .posicao
            .aplicar_vetor([f64::from(d[0]), f64::from(d[1]), f64::from(d[2])]);
    escala(para_dentro, -1.0)
}

fn vertices(x: &DesenhoFerragem) -> impl Iterator<Item = [f64; 3]> + '_ {
    x.triangulos.iter().flatten().copied()
}

// ---------------------------------------------------------------- tipos de ferragem

#[test]
fn balcao_tem_dobradicas_e_puxadores_desenhados_sem_aviso() {
    let p = projeto_balcao();
    let d = desenhos_do(&p);
    confere_limites(&d);
    assert!(d.avisos.is_empty(), "{:?}", d.avisos);
    let dobradicas = com_nome(&d, "dobradica");
    let puxadores = com_nome(&d, "puxador");
    assert!(dobradicas.len() >= 2, "{}", dobradicas.len());
    assert_eq!(puxadores.len(), 2, "um puxador por porta");
    // As ferragens internas (o grupo "Ferragens internas") ficam paradas no móvel: sem portadora.
    for x in d.desenhos.iter() {
        assert!(x.desenhado, "{} saiu como reserva", x.nome);
        assert!(!x.triangulos.is_empty());
        if x.nome != chapas::forma3d::NOME_DAS_FERRAGENS_INTERNAS {
            assert!(x.chapa.is_some(), "{} sem chapa portadora", x.nome);
        }
    }
}

#[test]
fn gaveteiro_tem_corredicas_e_puxadores_desenhados() {
    let p = projeto_gaveteiro();
    let d = desenhos_do(&p);
    confere_limites(&d);
    assert!(d.avisos.is_empty(), "{:?}", d.avisos);
    let corredicas = com_nome(&d, "corredica");
    assert_eq!(corredicas.len(), 6, "3 gavetas, 2 corrediças por gaveta");
    assert!(corredicas.iter().all(|x| x.desenhado));
    assert!(!com_nome(&d, "puxador").is_empty());
}

#[test]
fn a_saida_e_estavel_e_segue_a_ordem_das_ferragens() {
    let p = projeto_balcao();
    assert_eq!(desenhos_do(&p), desenhos_do(&p));
    let ordem: Vec<Id<FerragemAplicada>> = p.ferragens().iter().map(|(i, _)| i).collect();
    let desenhados: Vec<Id<FerragemAplicada>> = desenhos_do(&p)
        .desenhos
        .iter()
        .map(|x| x.ferragem)
        .collect();
    let mut pos = 0;
    for id_desenhado in desenhados {
        let at = ordem
            .iter()
            .position(|i| *i == id_desenhado)
            .expect("na tabela");
        assert!(at >= pos, "fora da ordem da tabela");
        pos = at;
    }
}

// ---------------------------------------------------------------- geometria que bate com a furação

#[test]
fn o_aro_do_caneco_fica_centrado_no_furo_da_porta() {
    let p = projeto_balcao();
    let d = desenhos_do(&p);
    for x in com_nome(&d, "dobradica") {
        let porta = p.obter(x.chapa.unwrap()).unwrap();
        // O caneco é o furo da porta (o primeiro furo da ferragem que está nela).
        let (face, fx, fy, diametro, _) = furos_da(porta, x.ferragem)
            .into_iter()
            .next()
            .expect("o caneco é um furo da porta");
        let boca = boca_no_movel(porta, face, fx, fy);
        let n = saida_no_movel(porta, face);
        // O aro fica 2 mm para fora da face: os vértices nesse plano e nesse raio formam o círculo.
        let raio = diametro / 2.0;
        let aro: Vec<[f64; 3]> = vertices(x)
            .filter(|v| {
                let d_v = subtrai(*v, boca);
                let ao_longo = produto(d_v, n);
                let radial = norma(subtrai(d_v, escala(n, ao_longo)));
                (ao_longo - 2.0).abs() <= 0.01 && (radial - raio).abs() <= 0.01
            })
            .collect();
        assert!(
            aro.len() >= 12,
            "o círculo do aro tem {} vértices",
            aro.len()
        );
        let centro = escala(
            aro.iter().fold([0.0; 3], |a, v| soma(a, *v)),
            1.0 / aro.len() as f64,
        );
        let desvio = subtrai(centro, boca);
        let perpendicular = subtrai(desvio, escala(n, produto(desvio, n)));
        assert!(
            norma(perpendicular) <= 0.01,
            "centro fora do furo: {perpendicular:?}"
        );
        assert!(
            (produto(desvio, n) - 2.0).abs() <= 0.01,
            "o aro não sai 2 mm da face"
        );
    }
}

fn norma(a: [f64; 3]) -> f64 {
    produto(a, a).sqrt()
}

#[test]
fn o_perfil_da_corredica_comeca_na_frente() {
    let p = projeto_gaveteiro();
    let d = desenhos_do(&p);
    for x in com_nome(&d, "corredica") {
        let gaveta = p.obter(x.chapa.unwrap()).unwrap();
        let ferragem = p.obter(x.ferragem).unwrap();
        // A frente é a ponta (X = 0 ou X = comprimento da lateral) cujo furo mais perto está a
        // `posicao` da ferragem; o primeiro furo é esse, e o perfil corre para dentro da gaveta.
        let dims = gaveta.dimensoes();
        let furos = furos_da(gaveta, x.ferragem);
        let comprimento = dims.comprimento.mm();
        let posicao = ferragem.posicao.mm();
        let xs: Vec<f64> = furos
            .iter()
            .map(|f| boca_local_x(gaveta, f.0, f.1, f.2))
            .collect();
        let furo_mais_perto = |ponta: f64| {
            xs.iter()
                .copied()
                .min_by(|a, b| (a - ponta).abs().total_cmp(&(b - ponta).abs()))
                .expect("furos")
        };
        let (tip, sentido) = if ((furo_mais_perto(0.0) - 0.0).abs() - posicao).abs() <= 0.01 {
            (0.0, 1.0)
        } else {
            assert!(
                ((furo_mais_perto(comprimento) - comprimento).abs() - posicao).abs() <= 0.01,
                "nenhuma ponta bate com a posição"
            );
            (comprimento, -1.0)
        };
        let primeiro = furos
            .iter()
            .min_by(|a, b| {
                (boca_local_x(gaveta, a.0, a.1, a.2) - tip)
                    .abs()
                    .total_cmp(&(boca_local_x(gaveta, b.0, b.1, b.2) - tip).abs())
            })
            .expect("furos da corrediça");
        let y_linha = boca_local_y(gaveta, primeiro.0, primeiro.1, primeiro.2);
        let z_face = boca_local_z(gaveta, primeiro.0, primeiro.1, primeiro.2);
        let frente = gaveta.posicao.aplicar([tip, y_linha, z_face]);
        let eixo = gaveta.posicao.aplicar_vetor([1.0, 0.0, 0.0]);
        // O perfil vai da frente para dentro da gaveta: nenhum vértice passa da frente (no
        // sentido oposto ao de dentro) e há vértices na própria frente (±0,5 mm).
        let s: Vec<f64> = vertices(x)
            .map(|v| produto(subtrai(v, frente), eixo) * sentido)
            .collect();
        assert!(s.iter().all(|v| *v >= -0.5), "perfil passa da frente");
        assert!(
            s.iter().filter(|v| v.abs() <= 0.5).count() >= 4,
            "o perfil não começa na frente"
        );
    }
}

fn boca_local_x(chapa: &Chapa, face: Face, x: f64, y: f64) -> f64 {
    face.ponto_local(
        chapa.dimensoes(),
        Medida::de_mm(x).unwrap(),
        Medida::de_mm(y).unwrap(),
        Medida::ZERO,
    )
    .em_mm()[0]
}

fn boca_local_y(chapa: &Chapa, face: Face, x: f64, y: f64) -> f64 {
    face.ponto_local(
        chapa.dimensoes(),
        Medida::de_mm(x).unwrap(),
        Medida::de_mm(y).unwrap(),
        Medida::ZERO,
    )
    .em_mm()[1]
}

fn boca_local_z(chapa: &Chapa, face: Face, x: f64, y: f64) -> f64 {
    face.ponto_local(
        chapa.dimensoes(),
        Medida::de_mm(x).unwrap(),
        Medida::de_mm(y).unwrap(),
        Medida::ZERO,
    )
    .em_mm()[2]
}

#[test]
fn o_puxador_fica_do_lado_de_fora_da_porta() {
    let p = projeto_balcao();
    let d = desenhos_do(&p);
    for x in com_nome(&d, "puxador") {
        let frente = p.obter(x.chapa.unwrap()).unwrap();
        // Centro do móvel: a média das caixas das chapas dele.
        let centro_movel = {
            let mut soma_c = [0.0; 3];
            let mut n = 0.0;
            for (_, c) in p.chapas_do_movel(id(MOVEL)) {
                let d_c = c.dimensoes();
                for k in 0..8 {
                    let canto = [
                        if k & 1 == 1 {
                            d_c.comprimento.mm()
                        } else {
                            0.0
                        },
                        if k & 2 == 2 { d_c.largura.mm() } else { 0.0 },
                        if k & 4 == 4 { d_c.espessura.mm() } else { 0.0 },
                    ];
                    soma_c = soma(soma_c, c.posicao.aplicar(canto));
                    n += 1.0;
                }
            }
            escala(soma_c, 1.0 / n)
        };
        let centro_frente = {
            let d_f = frente.dimensoes();
            let meio = [
                d_f.comprimento.mm() / 2.0,
                d_f.largura.mm() / 2.0,
                d_f.espessura.mm() / 2.0,
            ];
            frente.posicao.aplicar(meio)
        };
        let normal_principal = frente.posicao.aplicar_vetor([0.0, 0.0, 1.0]);
        let normal = if produto(normal_principal, subtrai(centro_frente, centro_movel)) >= 0.0 {
            normal_principal
        } else {
            escala(normal_principal, -1.0)
        };
        let centroide = escala(
            vertices(x).fold([0.0; 3], soma),
            1.0 / x.triangulos.len() as f64 / 3.0,
        );
        assert!(
            produto(subtrai(centroide, centro_frente), normal) > 0.0,
            "o puxador está do lado da porta, não de fora"
        );
    }
}

// ---------------------------------------------------------------- forma e entradas hostis

#[test]
fn forma_do_puxador_muda_o_desenho() {
    let mut p = projeto_balcao();
    let antes = desenhos_do(&p);
    let puxador = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.nome == "puxador")
        .map(|(i, _)| i)
        .expect("puxador");
    p.transacao("forma", |tx| {
        tx.alterar(puxador, |i| {
            i.forma = FormaFerragem {
                perfil: Some(PerfilPuxador::Concha),
                ..FormaFerragem::default()
            }
        })
    })
    .expect("forma");
    let depois = desenhos_do(&p);
    assert_ne!(antes, depois, "a concha tem outra geometria que a barra");
    assert!(depois.avisos.is_empty(), "{:?}", depois.avisos);
}

fn com_forma_no_json(p: &Projeto, mudar: impl FnOnce(&mut serde_json::Value)) -> Projeto {
    let mut v = serde_json::to_value(p).expect("json");
    mudar(&mut v);
    serde_json::from_value(v).expect("abre")
}

#[test]
fn medida_absurda_vira_reserva_com_aviso() {
    let p = projeto_balcao();
    let puxador = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.nome == "puxador")
        .map(|(i, _)| i)
        .expect("puxador");
    let q = com_forma_no_json(&p, |v| {
        v["itens_ferragem"][puxador.to_string()]["forma"] =
            serde_json::json!({ "comprimento": 1e6 });
    });
    let d = desenhos_do(&q);
    confere_limites(&d);
    let reservas: Vec<&DesenhoFerragem> = d.desenhos.iter().filter(|x| !x.desenhado).collect();
    assert!(
        !reservas.is_empty(),
        "o puxador com comprimento de 1e6 mm vira reserva"
    );
    assert!(
        d.avisos
            .iter()
            .any(|a| a.contains("caixa metálica de reserva")),
        "{:?}",
        d.avisos
    );
}

#[test]
fn afastamento_zero_e_comprimento_nominal_absurdo_nao_dao_panico() {
    let p = projeto_gaveteiro();
    let corredica = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.nome == "corredica")
        .map(|(i, _)| i)
        .expect("corredica");
    let puxador = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.nome == "puxador")
        .map(|(i, _)| i)
        .expect("puxador");
    let q = com_forma_no_json(&p, |v| {
        // Zero é recusado ao abrir (a validação do modelo); o mínimo positivo passa.
        v["itens_ferragem"][puxador.to_string()]["forma"] =
            serde_json::json!({ "afastamento": 0.001 });
        v["itens_ferragem"][corredica.to_string()]["forma"] = serde_json::json!({ "altura": 1e6 });
    });
    // A ferragem de comprimento nominal absurdo (dentro do JSON) também não quebra.
    let q = com_forma_no_json(&q, |v| {
        for (_, f) in v["ferragens"]
            .as_object_mut()
            .expect("ferragens")
            .iter_mut()
        {
            f["comprimento_nominal"] = serde_json::json!(2000.0);
        }
    });
    let d = desenhos_do(&q);
    confere_limites(&d);
    assert!(d.desenhos.iter().any(|x| !x.desenhado));
}

#[test]
fn ferragem_sem_furos_nao_tem_desenho_e_tem_aviso() {
    let mut p = projeto_balcao();
    // Só as ferragens com desenho dão aviso (todas, menos o tubo, o suporte do cabideiro e as
    // roldanas, que não têm furo para desenhar).
    let n_com_desenho = p
        .ferragens()
        .iter()
        .filter(|(_, f)| {
            p.obter(f.item).is_some_and(|i| {
                !matches!(
                    i.regra,
                    RegraFuracao::TuboCabideiro(_)
                        | RegraFuracao::SuporteCabideiro(_)
                        | RegraFuracao::SemUsinagem
                )
            })
        })
        .count();
    let chapas: Vec<Id<Chapa>> = p.chapas().iter().map(|(i, _)| i).collect();
    p.transacao("apagar furos", |tx| {
        for c in chapas {
            tx.alterar(c, |ch| {
                ch.usinagens
                    .retain(|u| !matches!(u.origem(), OrigemUsinagem::Ferragem(_)));
            })?;
        }
        Ok(())
    })
    .expect("apagar furos");
    let d = desenhos_do(&p);
    assert!(d.desenhos.is_empty(), "sem furos, sem desenho");
    assert_eq!(d.avisos.len(), n_com_desenho, "{:?}", d.avisos);
}

#[test]
fn chapa_girada_45_graus_nao_da_panico() {
    let mut p = projeto_balcao();
    let portas: Vec<Id<Chapa>> = p
        .chapas_do_movel(id(MOVEL))
        .filter(|(_, c)| c.papel == Papel::Porta)
        .map(|(i, _)| i)
        .collect();
    p.transacao("girar", |tx| {
        for c in &portas {
            tx.alterar(*c, |ch| {
                ch.posicao = ch.posicao.compor(&Transformacao::rotacao_z(45.0));
            })?;
        }
        Ok(())
    })
    .expect("girar");
    let d = desenhos_do(&p);
    confere_limites(&d);
    assert!(!d.desenhos.is_empty());
}

/// Projeto com um balcão cuja junção é por parafuso de montagem (a do padrão construtivo da receita,
/// que o pedido de inserção não escolhe).
fn projeto_balcao_com_parafuso() -> Projeto {
    let mut r = balcao(&materiais_partida(), &ferragens_partida());
    r.padrao.juncao = JuncaoCaixa::Parafuso;
    let mut p = projeto_com(Some(r));
    recalcular(&mut p);
    p
}

#[test]
fn juncao_por_parafuso_desenha_o_parafuso_de_montagem_nas_chapas() {
    let p = projeto_balcao_com_parafuso();
    let d = desenhos_do(&p);
    confere_limites(&d);
    assert!(d.avisos.is_empty(), "{:?}", d.avisos);
    let parafusos: Vec<&DesenhoFerragem> = d
        .individuais
        .iter()
        .filter(|x| x.nome == "parafuso")
        .collect();
    assert!(
        !parafusos.is_empty(),
        "a junção por parafuso não desenhou parafuso nenhum"
    );
    for x in parafusos {
        assert!(x.desenhado, "parafuso saiu como reserva");
        assert!(!x.triangulos.is_empty());
        // Ferragem interna: fica parada no móvel, sem portadora.
        assert!(
            x.chapa.is_none(),
            "parafuso interno não deveria ter portadora"
        );
    }
}
