//! Linhas-guia e pontos-guia do modelo livre (2D, PR 1): cálculo, criação, validação, reparo ao abrir e o que a guia não
//! afeta (A1, A2, A3 e as provas 1, 7 e 8 do A6). As provas de captura e de desenho ficam em `crates/editor/tests/`.

use modelo_livre::desenho;
use modelo_livre::guias::{
    ErroGuia, GuiaLivre, MAXIMO_DE_GUIAS, apagar_guias, apagar_todas_as_guias, criar_linha_guia,
    criar_ponto_guia, guias,
};
use modelo_livre::{
    AlvoRef, AlvosLivres, DVec3, ModeloLivre, Reparo, caixa_em_mm, contar_entidades, de_geometria,
    malha_do_modelo, medidas_do_modelo_mm, para_geometria, para_geometria_a_partir,
};
use sketchcraft::model::{Guide, Model};

fn caixa() -> ModeloLivre {
    let g = caixa_em_mm([600.0, 560.0, 720.0]).expect("caixa");
    de_geometria(&g).expect("abre").0
}

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn guia_de_teste(id: u32, p: DVec3, dir: Option<DVec3>) -> Guide {
    Guide { id, p, dir }
}

/// A1: a linha sai com direção unitária e no sentido canônico (a primeira componente não nula, positiva).
#[test]
fn linha_criada_tem_direcao_unitaria_e_sentido_canonico() {
    let mut m = ModeloLivre::novo();
    let (id, nova) = criar_linha_guia(&mut m, v(0.0, 0.1, 0.0), v(-3.0, 0.0, 0.0)).expect("cria");
    assert!(nova);
    let lidas = guias(m.modelo());
    assert_eq!(lidas.len(), 1);
    let g: &GuiaLivre = &lidas[0];
    assert_eq!(g.id, id);
    let d = g.direcao.expect("é linha");
    assert!((d - v(1.0, 0.0, 0.0)).length() < 1e-12, "{d:?}");
}

/// A1: o ponto-guia não tem direção.
#[test]
fn ponto_guia_criado_e_lido_sem_direcao() {
    let mut m = ModeloLivre::novo();
    let (id, nova) = criar_ponto_guia(&mut m, v(0.2, 0.3, 0.4)).expect("cria");
    assert!(nova);
    let lidas = guias(m.modelo());
    assert_eq!(lidas.len(), 1);
    assert_eq!(lidas[0].id, id);
    assert_eq!(lidas[0].direcao, None);
    assert_eq!(lidas[0].ponto, v(0.2, 0.3, 0.4));
}

/// A1: o que não é finito, o que passa de ±1000 m e a direção de comprimento menor que 1e-9 são recusados. Em 1000 m
/// exatos a guia entra.
#[test]
fn criar_recusa_ponto_e_direcao_que_nao_valem() {
    let mut m = ModeloLivre::novo();
    let x = v(0.0, 0.0, 0.0);
    let d = v(1.0, 0.0, 0.0);
    assert_eq!(
        criar_ponto_guia(&mut m, v(f64::NAN, 0.0, 0.0)),
        Err(ErroGuia::Invalida)
    );
    assert_eq!(
        criar_ponto_guia(&mut m, v(1000.5, 0.0, 0.0)),
        Err(ErroGuia::Invalida)
    );
    assert_eq!(
        criar_linha_guia(&mut m, x, v(0.0, 0.0, 0.0)),
        Err(ErroGuia::Invalida)
    );
    assert_eq!(
        criar_linha_guia(&mut m, x, v(f64::NAN, 0.0, 0.0)),
        Err(ErroGuia::Invalida)
    );
    assert_eq!(
        criar_linha_guia(&mut m, v(f64::INFINITY, 0.0, 0.0), d),
        Err(ErroGuia::Invalida)
    );
    assert!(guias(m.modelo()).is_empty(), "nada entrou");
    assert_eq!(
        criar_ponto_guia(&mut m, v(1000.0, -1000.0, 0.0)).map(|r| r.1),
        Ok(true)
    );
}

/// A6.1: a guia paralela à aresta de baixo da frente, a 0,250 m, fica a 0,250 m dela; a mesma guia com a direção
/// invertida e o ponto 3 m adiante na reta não nasce (devolve o id da que existe, sem mudar nada).
#[test]
fn prova_1_distancia_da_aresta_e_guia_repetida_nao_nasce() {
    let mut m = caixa();
    let alvos = AlvosLivres::de_modelo(&m);
    // a aresta de baixo da frente: y = 0, z = 0, paralela a X (a caixa de 600 mm tem canto em 0,0,0)
    let aresta = alvos
        .arestas
        .iter()
        .find(|a| {
            a.a.y.abs() < 1e-12 && a.a.z.abs() < 1e-12 && a.b.y.abs() < 1e-12 && a.b.z.abs() < 1e-12
        })
        .expect("aresta de baixo da frente");
    let pa = aresta.a;
    let d = (aresta.b - aresta.a).normalize();
    let pg = pa + v(0.3, 0.25, 0.0);
    let (id, nova) = criar_linha_guia(&mut m, pg, d).expect("cria");
    assert!(nova);
    let guia = guias(m.modelo())[0];
    let distancia = ((guia.ponto - pa) - ((guia.ponto - pa).dot(d)) * d).length();
    assert!((distancia - 0.250).abs() < 1e-9, "{distancia}");

    let antes = m.modelo().clone();
    let ponto_3m_adiante = pg + 3.0 * (-d);
    let (id2, nova2) = criar_linha_guia(&mut m, ponto_3m_adiante, -d).expect("repetida");
    assert!(!nova2);
    assert_eq!(id2, id);
    assert_eq!(guias(m.modelo()).len(), 1);
    assert_eq!(m.modelo().guides.len(), antes.guides.len());
    assert_eq!(m.modelo().next_id, antes.next_id);
}

/// A1: ponto-guia a menos de 1e-6 m de outro não nasce; a 1e-5 m nasce.
#[test]
fn ponto_guia_repetido_so_com_distancia_menor_que_um_micrometro() {
    let mut m = ModeloLivre::novo();
    let (id, _) = criar_ponto_guia(&mut m, v(0.1, 0.1, 0.1)).expect("cria");
    assert_eq!(
        criar_ponto_guia(&mut m, v(0.1 + 1e-7, 0.1, 0.1)),
        Ok((id, false))
    );
    let (outro, nova) = criar_ponto_guia(&mut m, v(0.1 + 1e-5, 0.1, 0.1)).expect("cria");
    assert!(nova);
    assert_ne!(outro, id);
}

/// A1: uma linha de direção não paralela a outra, que passa pelo mesmo ponto, é guia nova.
#[test]
fn linha_nao_paralela_nao_e_repetida() {
    let mut m = ModeloLivre::novo();
    let (_, _) = criar_linha_guia(&mut m, v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)).expect("cria");
    let (_, nova) = criar_linha_guia(&mut m, v(0.0, 0.0, 0.0), v(0.0, 1.0, 0.0)).expect("cria");
    assert!(nova);
    assert_eq!(guias(m.modelo()).len(), 2);
}

/// A6.8: a 201ª guia é `Demais`; a 200ª entra.
#[test]
fn prova_8_201a_guia_e_demais() {
    let mut m = ModeloLivre::novo();
    for i in 0..MAXIMO_DE_GUIAS {
        let (_, nova) = criar_ponto_guia(&mut m, v(i as f64 * 0.001, 0.1, 0.0)).expect("cabe");
        assert!(nova);
    }
    assert_eq!(guias(m.modelo()).len(), MAXIMO_DE_GUIAS);
    assert_eq!(
        criar_ponto_guia(&mut m, v(0.5, 0.5, 0.5)),
        Err(ErroGuia::Demais)
    );
    assert_eq!(guias(m.modelo()).len(), MAXIMO_DE_GUIAS);
}

/// A1: apagar por id devolve quantas saíram; apagar todas esvazia a lista; apagar de novo não mexe em nada.
#[test]
fn apagar_guias_por_id_e_todas() {
    let mut m = ModeloLivre::novo();
    let (a, _) = criar_ponto_guia(&mut m, v(0.0, 0.0, 0.0)).expect("a");
    let (b, _) = criar_ponto_guia(&mut m, v(0.5, 0.0, 0.0)).expect("b");
    criar_linha_guia(&mut m, v(0.0, 0.5, 0.0), v(1.0, 0.0, 0.0)).expect("c");
    assert_eq!(apagar_guias(&mut m, &[a, 99_999]), Ok(1));
    assert_eq!(guias(m.modelo()).iter().filter(|g| g.id == b).count(), 1);
    assert_eq!(apagar_todas_as_guias(&mut m), Ok(2));
    assert!(guias(m.modelo()).is_empty());
    assert_eq!(apagar_todas_as_guias(&mut m), Ok(0));
}

/// A1: `guias` deixa de fora as que não valem (direção de comprimento 2, id repetido depois da primeira) e devolve as
/// válidas por id crescente, com a direção unitária.
#[test]
fn guias_le_so_as_validas_por_id_crescente() {
    let m = Model {
        guides: vec![
            guia_de_teste(7, v(0.0, 0.0, 0.0), Some(v(1.0, 0.0, 0.0))),
            guia_de_teste(3, v(0.1, 0.0, 0.0), Some(v(2.0, 0.0, 0.0))),
            guia_de_teste(7, v(0.2, 0.0, 0.0), None),
            guia_de_teste(5, v(0.3, 0.0, 0.0), None),
        ],
        ..Default::default()
    };
    let lidas = guias(&m);
    let ids: Vec<u32> = lidas.iter().map(|g| g.id).collect();
    assert_eq!(ids, vec![5, 7]);
    assert_eq!(lidas[1].ponto, v(0.0, 0.0, 0.0));
}

/// A2: o reparo ao abrir tira o que não vale (ponto não finito, direção zero, ponto fora do limite, id repetido e direção
/// não finita), normaliza a direção de comprimento 2 sem relato, e fica com as boas.
#[test]
fn reparo_ao_abrir_tira_o_que_nao_vale_e_normaliza_a_direcao() {
    let mut modelo = caixa().modelo().clone();
    modelo.guides = vec![
        guia_de_teste(1000, v(0.1, 0.0, 0.0), Some(v(1.0, 0.0, 0.0))),
        guia_de_teste(1001, v(f64::NAN, 0.0, 0.0), None),
        guia_de_teste(1002, v(0.2, 0.0, 0.0), Some(DVec3::ZERO)),
        guia_de_teste(1003, v(2000.0, 0.0, 0.0), None),
        guia_de_teste(1000, v(0.5, 0.5, 0.0), None),
        guia_de_teste(1004, v(0.3, 0.3, 0.0), Some(v(2.0, 0.0, 0.0))),
        guia_de_teste(1005, v(0.0, 0.0, 0.4), Some(v(0.0, f64::NAN, 0.0))),
    ];
    let (m, reparos) = ModeloLivre::de_model(modelo).expect("abre");
    let guias_reparadas: Vec<&Reparo> = reparos
        .iter()
        .filter(|r| matches!(r, Reparo::Guia { .. }))
        .collect();
    let motivos: Vec<(u32, &str)> = reparos
        .iter()
        .filter_map(|r| match r {
            Reparo::Guia { id, motivo, .. } => Some((*id, *motivo)),
            _ => None,
        })
        .collect();
    assert_eq!(
        motivos,
        vec![
            (1001, "ponto não finito"),
            (1002, "direção de comprimento zero"),
            (1003, "ponto fora do limite"),
            (1000, "id repetido"),
            (1005, "direção não finita"),
        ],
        "{guias_reparadas:?}"
    );
    let lidas = guias(m.modelo());
    let ids: Vec<u32> = lidas.iter().map(|g| g.id).collect();
    assert_eq!(ids, vec![1000, 1004]);
    let d = lidas[1].direcao.expect("linha");
    assert!((d - v(1.0, 0.0, 0.0)).length() < 1e-12);
    // a direção de comprimento 2 não gera relato: nada sobre a 1004 entre os reparos
    assert!(
        !reparos
            .iter()
            .any(|r| matches!(r, Reparo::Guia { id: 1004, .. }))
    );
}

/// A2: uma direção de números finitos, mas de comprimento que estoura (1e200), não se normaliza (viraria zero): a guia sai
/// com o reparo, em vez de ficar no modelo sem aparecer.
#[test]
fn reparo_tira_a_direcao_de_comprimento_infinito() {
    let modelo = Model {
        guides: vec![guia_de_teste(1, v(0.0, 0.0, 0.0), Some(v(1e200, 0.0, 0.0)))],
        next_id: 1,
        ..Default::default()
    };
    let (m, reparos) = ModeloLivre::de_model(modelo).expect("abre");
    assert!(
        matches!(reparos[..], [Reparo::Guia { id: 1, .. }]),
        "{reparos:?}"
    );
    assert!(m.modelo().guides.is_empty(), "{:?}", m.modelo().guides);
}

/// A2: o texto do reparo segue o padrão das vizinhas.
#[test]
fn texto_do_reparo_de_guia() {
    let r = Reparo::Guia {
        id: 12,
        motivo: "ponto fora do limite",
        onde: String::new(),
    };
    assert_eq!(
        r.to_string(),
        "linha-guia 12 retirada: ponto fora do limite"
    );
    let r = Reparo::Guia {
        id: 4,
        motivo: "id repetido",
        onde: " (no componente \"Gaveta\")".into(),
    };
    assert_eq!(
        r.to_string(),
        "linha-guia 4 retirada: id repetido (no componente \"Gaveta\")"
    );
}

/// A2: um modelo com mais de 200 guias válidas abre com a reparação: saem as de maior id (uma por guia que sobra).
#[test]
fn reparo_ao_abrir_recorta_acima_do_teto_pelas_de_menor_id() {
    let modelo = Model {
        guides: (1..=(MAXIMO_DE_GUIAS as u32 + 1))
            .map(|id| guia_de_teste(id, v(id as f64 * 0.001, 0.0, 0.0), None))
            .collect(),
        ..Default::default()
    };
    let (m, reparos) = ModeloLivre::de_model(modelo).expect("abre");
    let sobrou: Vec<&Reparo> = reparos
        .iter()
        .filter(|r| matches!(r, Reparo::Guia { .. }))
        .collect();
    assert_eq!(sobrou.len(), 1);
    assert!(matches!(
        sobrou[0],
        Reparo::Guia { id, motivo: "demais guias", .. } if *id == MAXIMO_DE_GUIAS as u32 + 1
    ));
    assert_eq!(guias(m.modelo()).len(), MAXIMO_DE_GUIAS);
}

/// A2 (prova 7, por `de_model`): um NaN não passa pelo arquivo (o JSON não o carrega), mas em memória ele abre com o
/// reparo, e a guia boa fica.
#[test]
fn nan_em_memoria_abre_com_reparo() {
    let mut modelo = caixa().modelo().clone();
    modelo.guides = vec![
        guia_de_teste(1, v(f64::NAN, 0.0, 0.0), None),
        guia_de_teste(2, v(0.1, 0.1, 0.1), None),
    ];
    let (m, reparos) = ModeloLivre::de_model(modelo).expect("abre com o reparo");
    assert_eq!(
        reparos
            .iter()
            .filter(|r| matches!(
                r,
                Reparo::Guia {
                    id: 1,
                    motivo: "ponto não finito",
                    ..
                }
            ))
            .count(),
        1
    );
    assert_eq!(
        guias(m.modelo()).iter().map(|g| g.id).collect::<Vec<_>>(),
        vec![2]
    );
}

/// A6.7 (a ida e a volta da geometria, que é o que o arquivo guarda): as mesmas guias e nenhum reparo ao abrir.
#[test]
fn ida_e_volta_da_geometria_guarda_as_guias_sem_reparo() {
    let mut m = caixa();
    criar_ponto_guia(&mut m, v(0.1, 0.2, 0.3)).expect("a");
    criar_linha_guia(&mut m, v(0.0, 0.25, 0.0), v(1.0, 0.0, 0.0)).expect("b");
    let g = para_geometria(&m).expect("geometria");
    let texto = serde_json::to_string(&g).expect("texto");
    let lido: modelo::GeometriaLivre = serde_json::from_str(&texto).expect("lê o texto");
    let (volta, reparos) = de_geometria(&lido).expect("abre");
    assert!(reparos.is_empty(), "{reparos:?}");
    assert_eq!(guias(volta.modelo()), guias(m.modelo()));
    assert_eq!(guias(volta.modelo()).len(), 2);
}

/// A3: com 3 guias no modelo (uma a 5 m da caixa), a contagem de entidades, a malha, as medidas e o `vazio` são os
/// mesmos de sem guia.
#[test]
fn guia_nao_muda_contagem_malha_medidas_nem_vazio() {
    let sem = caixa();
    let mut com = caixa();
    criar_ponto_guia(&mut com, v(0.1, 0.1, 0.1)).expect("a");
    criar_linha_guia(&mut com, v(0.0, 0.25, 0.0), v(1.0, 0.0, 0.0)).expect("b");
    criar_linha_guia(&mut com, v(5.0, 0.0, 0.0), v(0.0, 0.0, 1.0)).expect("c: a 5 m");
    assert_eq!(guias(com.modelo()).len(), 3);
    assert_eq!(
        contar_entidades(sem.modelo()),
        contar_entidades(com.modelo())
    );
    assert_eq!(sem.vazio(), com.vazio());
    assert_eq!(malha_do_modelo(&sem), malha_do_modelo(&com));
    assert_eq!(medidas_do_modelo_mm(&sem), medidas_do_modelo_mm(&com));
}

/// A3: um modelo só com guias é vazio (ao sair do modo, o objeto vazio some, como hoje).
#[test]
fn modelo_so_com_guias_e_vazio() {
    let mut m = ModeloLivre::novo();
    criar_ponto_guia(&mut m, v(0.1, 0.1, 0.1)).expect("a");
    assert!(m.vazio());
    assert_eq!(contar_entidades(m.modelo()), 0);
}

/// A3: a gravação incremental sai igual à completa, com guias.
#[test]
fn gravacao_incremental_igual_a_completa_com_guias() {
    let antes = caixa();
    let mut depois = antes.clone();
    criar_ponto_guia(&mut depois, v(0.1, 0.1, 0.1)).expect("a");
    let geo_antes = para_geometria(&antes).expect("antes");
    let completa = para_geometria(&depois).expect("completa");
    let incremental = para_geometria_a_partir(&antes, &geo_antes, &depois).expect("incremental");
    assert_eq!(incremental, completa);
}

/// A3: desenhar linha, apagar aresta, puxar e contorno paralelo não mexem nas guias (mesmo com a caixa mudando).
#[test]
fn desenho_puxar_apagar_e_contorno_nao_mexem_nas_guias() {
    let mut m = caixa();
    criar_linha_guia(&mut m, v(0.0, 0.25, 0.0), v(1.0, 0.0, 0.0)).expect("linha");
    criar_ponto_guia(&mut m, v(0.1, 0.1, 0.1)).expect("ponto");
    let antes = guias(m.modelo());
    let alvos = AlvosLivres::de_modelo(&m);
    let topo = alvos
        .faces
        .iter()
        .find(|f| f.normal.z > 0.999)
        .map(|f| f.id)
        .expect("face de cima");
    let aresta = alvos
        .arestas_escolheveis()
        .next()
        .map(|a| a.id)
        .expect("aresta");

    desenho::desenhar_linha(&mut m, None, v(0.05, 0.05, 0.72), v(0.3, 0.05, 0.72), None)
        .expect("desenha");
    assert_eq!(guias(m.modelo()), antes, "desenhar");
    desenho::apagar(&mut m, &[AlvoRef::Aresta(aresta)], None).expect("apaga aresta");
    assert_eq!(guias(m.modelo()), antes, "apagar");
    modelo_livre::puxar::puxar(&mut m, topo, 0.05, None).expect("puxa");
    assert_eq!(guias(m.modelo()), antes, "puxar");
    let alvos = AlvosLivres::de_modelo(&m);
    let topo = alvos
        .faces
        .iter()
        .find(|f| f.normal.z > 0.999)
        .map(|f| f.id)
        .expect("face de cima");
    desenho::contorno_paralelo(&mut m, topo, 0.04, None).expect("contorno");
    assert_eq!(guias(m.modelo()), antes, "contorno paralelo");
}

/// A6.8 e A1: a lista do `criar_*` não confunde linha de direção paralela com ponto; a guia sem direção nunca é
/// repetida por uma linha.
#[test]
fn ponto_e_linha_no_mesmo_lugar_nao_se_repetem() {
    let mut m = ModeloLivre::novo();
    criar_ponto_guia(&mut m, v(0.1, 0.1, 0.1)).expect("ponto");
    let (_, nova) = criar_linha_guia(&mut m, v(0.1, 0.1, 0.1), v(0.0, 0.0, 1.0)).expect("linha");
    assert!(nova);
    assert_eq!(guias(m.modelo()).len(), 2);
}

/// A6.7 (arquivo montado à mão): a geometria como o arquivo a guarda (JSON), com id de guia repetido, direção zero, ponto
/// a 2000 m e direção de comprimento 2. Abre com um `Reparo::Guia` para cada ruim (a direção de comprimento 2 é
/// normalizada sem relato), e as boas ficam.
#[test]
fn arquivo_montado_a_mao_com_guia_ruim_abre_com_reparo_por_guia() {
    let texto = serde_json::json!({
        "formato": 1,
        "next_id": 9,
        "vertices": {
            "1": {"p": [0.0, 0.0, 0.0]},
            "2": {"p": [1.0, 0.0, 0.0]},
            "3": {"p": [1.0, 1.0, 0.0]},
            "4": {"p": [0.0, 1.0, 0.0]}
        },
        "edges": {"5": {"a": 1, "b": 2}},
        "faces": {"6": {"outer": [1, 2, 3, 4], "holes": [], "material": "madeira"}},
        "groups": {"7": {"name": "tampo"}},
        "materials": {"madeira": {"color": [0.6, 0.4, 0.2], "opacity": 1.0}},
        "active_group": null,
        "units": "m",
        "guides": [
            {"id": 1, "p": [0.1, 0.2, 0.3], "dir": [1.0, 0.0, 0.0]},
            {"id": 1, "p": [0.4, 0.4, 0.4], "dir": null},
            {"id": 2, "p": [0.5, 0.5, 0.5], "dir": [0.0, 0.0, 0.0]},
            {"id": 3, "p": [2000.0, 0.0, 0.0], "dir": null},
            {"id": 4, "p": [0.6, 0.6, 0.6], "dir": [2.0, 0.0, 0.0]}
        ]
    });
    let geo: modelo::GeometriaLivre = serde_json::from_value(texto).expect("geometria à mão");
    let (m, reparos) = de_geometria(&geo).expect("abre");
    let motivos: Vec<(u32, &str)> = reparos
        .iter()
        .filter_map(|r| match r {
            Reparo::Guia { id, motivo, .. } => Some((*id, *motivo)),
            _ => None,
        })
        .collect();
    assert_eq!(
        motivos,
        vec![
            (1, "id repetido"),
            (2, "direção de comprimento zero"),
            (3, "ponto fora do limite"),
        ]
    );
    let ids: Vec<u32> = guias(m.modelo()).iter().map(|g| g.id).collect();
    assert_eq!(ids, vec![1, 4]);
}
