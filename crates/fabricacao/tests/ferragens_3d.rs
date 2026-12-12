//! O desenho 3D das ferragens não muda a fabricação. Um projeto com móveis de todos os pontos de
//! partida do `chapas` (porta de correr, balcão misto, junção por parafuso, aéreo basculante) e com
//! todos os modelos de ferragem sai com as mesmas saídas (lista, orçamento, DXF, etiquetas, plano de corte) byte a
//! byte, com e sem forma nos itens; e as chapas e as usinagens ficam iguais.

use std::collections::{BTreeMap, BTreeSet};

use chapas::pontos_de_partida::{
    FerragensPartida, MateriaisPartida, aereo, aereo_basculante, balcao, balcao_de_pia,
    balcao_misto, gaveteiro, nicho, roupeiro_de_correr, torre,
};
use fabricacao::exportar::{chave_do_aviso, verificar_exportacao};
use fabricacao::{Nivel, Verificacao, exportar, perfis_de_fabrica};
use modelo::*;

const DATA: &str = "2026-12-04";

fn chapa_mat(nome: &str, codigo: &str, espessura: f64) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_mm(espessura).expect("mm"),
            comprimento: Medida::de_mm(2750.0).expect("mm"),
            largura: Medida::de_mm(1850.0).expect("mm"),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn fita_mat() -> Material {
    Material {
        nome: "Fita".into(),
        codigo: "FT".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_mm(22.0).expect("mm"),
            espessura: Medida::de_mm(1.0).expect("mm"),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

/// Item de ferragem já conferido (sem isso a exportação de usinagem fica bloqueada pelo FB009 e
/// o DXF não sai).
fn item(nome: &str, codigo: &str, tipo: &str, unidade: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: tipo.into(),
        unidade: unidade.into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: Some(Conferencia {
            data: "2026-12-03".into(),
            por: "Teste".into(),
        }),
    }
}

/// Projeto com um balcão (par de portas: dobradiças e puxadores) e um gaveteiro (corrediças e
/// puxadores nas frentes), já gerados.
fn projeto() -> Projeto {
    let mut p = Projeto::novo("Ferragens 3D");
    let mut moveis = Vec::new();
    p.transacao("montar", |tx| {
        let caixa = tx.inserir(chapa_mat("MDF 15", "MDF15", 15.0));
        let fundo = tx.inserir(chapa_mat("MDF 6", "MDF6", 6.0));
        let frente = tx.inserir(chapa_mat("MDF 18", "MDF18", 18.0));
        let fita = tx.inserir(fita_mat());
        let minifix = tx.inserir(item(
            "Minifix",
            "MIN",
            "minifix",
            "un",
            RegraFuracao::minifix(),
        ));
        let cavilha = tx.inserir(item(
            "Cavilha",
            "CAV",
            "cavilha",
            "un",
            RegraFuracao::cavilha(),
        ));
        let suporte = tx.inserir(item(
            "Suporte",
            "SUP",
            "suporte",
            "un",
            RegraFuracao::suporte_prateleira(),
        ));
        let dobradica = tx.inserir(item(
            "Dobradiça caneco 35",
            "DOB",
            "dobradiça",
            "un",
            RegraFuracao::dobradica_caneco(),
        ));
        let mut corredica = item(
            "Corrediça telescópica",
            "COR",
            "corrediça",
            "par",
            RegraFuracao::corredica_telescopica(),
        );
        corredica.pecas_por_unidade = 2;
        let corredica = tx.inserir(corredica);
        let pistao = tx.inserir(item(
            "Pistão",
            "PIS",
            "pistão",
            "un",
            RegraFuracao::pistao(),
        ));
        let trilho = tx.inserir(item(
            "Trilho",
            "TRI",
            "trilho",
            "un",
            RegraFuracao::trilho(),
        ));
        let roldanas = tx.inserir(item(
            "Roldana",
            "ROL",
            "roldana",
            "kit",
            RegraFuracao::sem_usinagem(),
        ));
        let ligacao = tx.inserir(item(
            "Dobradiça de ligação",
            "LIG",
            "dobradiça de ligação",
            "un",
            RegraFuracao::dobradica_de_ligacao(),
        ));
        let parafuso = tx.inserir(item(
            "Parafuso",
            "PAR",
            "parafuso",
            "un",
            RegraFuracao::parafuso_montagem(),
        ));
        let puxador = tx.inserir(item(
            "Puxador barra",
            "PUX",
            "puxador",
            "un",
            RegraFuracao::puxador(),
        ));
        let ferragens = FerragensPartida {
            minifix: Some(minifix),
            cavilha: Some(cavilha),
            parafuso: Some(parafuso),
            suporte_prateleira: Some(suporte),
            dobradica: Some(dobradica),
            puxador: Some(puxador),
            pistao: Some(pistao),
            trilho: Some(trilho),
            roldanas: Some(roldanas),
            ligacao: Some(ligacao),
            ferragem_de_canto: None,
        };
        let materiais = MateriaisPartida {
            caixa,
            fundo,
            frente,
            fita_caixa: Some(fita),
            fita_frente: Some(fita),
        };
        let ambiente = tx.inserir(Ambiente {
            codigo: 0,
            nome: "Cozinha".into(),
            pe_direito: 2600.0,
            ordem: 1,
            nivel: None,
            etiquetas: vec![],
        });
        // A junção por parafuso é a do padrão construtivo da receita (o pedido não a escolhe).
        let mut de_pia_com_parafuso = balcao_de_pia(&materiais, &ferragens);
        de_pia_com_parafuso.padrao.juncao = JuncaoCaixa::Parafuso;
        for (nome, receita) in [
            ("Balcão", balcao(&materiais, &ferragens)),
            ("Gaveteiro", gaveteiro(&materiais, &ferragens, corredica)),
            (
                "Balcão misto",
                balcao_misto(&materiais, &ferragens, corredica),
            ),
            ("Aéreo", aereo(&materiais, &ferragens)),
            ("Torre", torre(&materiais, &ferragens)),
            ("Aéreo basculante", aereo_basculante(&materiais, &ferragens)),
            ("Nicho", nicho(&materiais, &ferragens)),
            ("Balcão de pia com parafuso", de_pia_com_parafuso),
            (
                "Roupeiro de correr",
                roupeiro_de_correr(&materiais, &ferragens),
            ),
        ] {
            moveis.push(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: nome.into(),
                posicao: Transformacao::identidade(),
                receita: Some(receita),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }));
        }
        Ok(())
    })
    .expect("montar");
    // Uma só sequência de ids para todos os móveis: cada um gera as próprias chapas.
    let mut ids = chapas::IdsSequenciais::novo(0x1000);
    for m in moveis {
        chapas::recalcular_movel(&mut p, m, &mut ids).expect("recalcular");
    }
    p
}

/// As verificações de exportação de cada perfil de fábrica, de um estado do projeto.
fn verificacoes(p: &Projeto) -> Vec<Vec<Verificacao>> {
    perfis_de_fabrica()
        .iter()
        .map(|perfil| verificar_exportacao(p, perfil))
        .collect()
}

/// Os avisos aceitos de cada perfil, a partir das verificações de um estado. O aceite é do
/// usuário: quem exporta confirma os avisos que existem agora.
fn avisos_aceitos(verificacoes: &[Vec<Verificacao>]) -> Vec<BTreeSet<String>> {
    verificacoes
        .iter()
        .map(|vs| {
            vs.iter()
                .filter(|v| v.nivel == Nivel::Aviso)
                .map(chave_do_aviso)
                .collect()
        })
        .collect()
}

/// Todas as saídas de fabricação, de todos os perfis de fábrica (a lista, o orçamento, o resumo,
/// as etiquetas e o DXF de furação são de perfis diferentes). Cada perfil exporta com os avisos
/// `aceitos` que lhe cabem (ver [`avisos_aceitos`]): o teste compara o que sai.
fn saidas(p: &Projeto, aceitos: &[BTreeSet<String>]) -> BTreeMap<String, Vec<u8>> {
    let mut todas = BTreeMap::new();
    for (indice, (perfil, aceitos_do_perfil)) in
        perfis_de_fabrica().into_iter().zip(aceitos).enumerate()
    {
        for (caminho, bytes) in exportar(p, &perfil, DATA, aceitos_do_perfil)
            .expect("exporta")
            .arquivos
        {
            todas.insert(format!("perfil{indice}/{caminho}"), bytes);
        }
    }
    todas
}

/// Leva todos os itens de ferragem a ter forma não vazia (as sete medidas), e recalcula os móveis.
fn com_forma(p: &mut Projeto) {
    let itens: Vec<Id<ItemFerragem>> = p.itens_ferragem().iter().map(|(i, _)| i).collect();
    let moveis: Vec<Id<Movel>> = p.moveis().iter().map(|(i, _)| i).collect();
    p.transacao("forma", |tx| {
        for i in &itens {
            tx.alterar(*i, |it| {
                it.forma = FormaFerragem {
                    perfil: Some(PerfilPuxador::Concha),
                    comprimento: Some(Medida::de_mm(200.0).expect("mm")),
                    secao: Some(Medida::de_mm(12.0).expect("mm")),
                    afastamento: Some(Medida::de_mm(30.0).expect("mm")),
                    altura: Some(Medida::de_mm(50.0).expect("mm")),
                    espessura: Some(Medida::de_mm(13.0).expect("mm")),
                    comprimento_braco: Some(Medida::de_mm(70.0).expect("mm")),
                    largura: Some(Medida::de_mm(40.0).expect("mm")),
                    diametro: Some(Medida::de_mm(16.0).expect("mm")),
                }
            })?;
        }
        Ok(())
    })
    .expect("forma");
    let mut ids = chapas::IdsSequenciais::novo(0x9000);
    for m in moveis {
        chapas::recalcular_movel(p, m, &mut ids).expect("recalcular");
    }
}

/// Chapas e usinagens do projeto, em forma comparável.
fn chapas_e_usinagens(p: &Projeto) -> serde_json::Value {
    let chapas: Vec<serde_json::Value> = p
        .chapas()
        .iter()
        .map(|(i, c)| serde_json::json!({ "id": i.to_string(), "chapa": serde_json::to_value(c).expect("json") }))
        .collect();
    serde_json::Value::Array(chapas)
}

#[test]
fn a_fabricacao_sai_igual_com_e_sem_a_forma_do_desenho() {
    let mut p = projeto();
    // Os avisos aceitos saem UMA vez, do estado A. Se a forma criasse um aviso de fabricação
    // novo, ele seria aceito em silêncio em B (e para o usuário a exportação pediria um aceite
    // novo): por isso as verificações de A e de B têm de ser iguais, perfil a perfil.
    let verificacoes_a = verificacoes(&p);
    let aceitos = avisos_aceitos(&verificacoes_a);
    let a = saidas(&p, &aceitos);
    // As saídas que importam para o teste estão mesmo lá (não só um conjunto vazio).
    assert!(
        a.keys().any(|k| k.ends_with(".csv")),
        "{:?}",
        a.keys().collect::<Vec<_>>()
    );
    assert!(
        a.keys().any(|k| k.ends_with(".dxf")),
        "{:?}",
        a.keys().collect::<Vec<_>>()
    );
    let chapas_antes = chapas_e_usinagens(&p);

    com_forma(&mut p);
    let verificacoes_b = verificacoes(&p);
    assert_eq!(
        verificacoes_a, verificacoes_b,
        "a forma mudou as verificações de fabricação (um aviso novo pediria aceite)"
    );
    let b = saidas(&p, &aceitos);

    assert_eq!(a, b, "a fabricação mudou com a forma do desenho");
    assert_eq!(
        chapas_antes,
        chapas_e_usinagens(&p),
        "chapas e usinagens mudaram"
    );
}

#[test]
fn o_projeto_com_forma_mantem_as_ferragens_do_desenho() {
    let mut p = projeto();
    com_forma(&mut p);
    let ferragens_com_desenho = p
        .ferragens()
        .iter()
        .filter(|(_, f)| {
            p.obter(f.item).is_some_and(|i| {
                matches!(
                    i.regra,
                    RegraFuracao::DobradicaCaneco(_)
                        | RegraFuracao::CorredicaTelescopica(_)
                        | RegraFuracao::Puxador(_)
                )
            })
        })
        .count();
    assert!(ferragens_com_desenho >= 6, "{ferragens_com_desenho}");
    let d = chapas::forma3d::desenhar_ferragens(&p, chapas::forma3d::Detalhe::Completo);
    assert!(d.desenhos.len() >= ferragens_com_desenho, "{:?}", d.avisos);
}
