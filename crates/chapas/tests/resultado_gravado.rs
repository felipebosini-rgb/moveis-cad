//! Resultado gravado de cada ponto de partida e do exemplo da especificação.
//!
//! Para regravar depois de uma mudança intencional (e conferida) no motor:
//! `ATUALIZAR_DADOS=1 cargo test -p chapas --test resultado_gravado`.

mod comum;

use std::path::PathBuf;

use chapas::geometria::{ChapaNoEspaco, Eixo, caixa_envolvente};
use chapas::pontos_de_partida::{
    aereo, aereo_basculante, balcao, balcao_de_pia, balcao_misto, gaveteiro, nicho, torre,
};
use chapas::verificacao::fnv1a_64;
use comum::*;
use modelo::{
    Canto, Chapa, Id, Lado, Medida, OrigemUsinagem, Papel, Passa, Receita, TipoDeCanto,
    TipoFerragem, Trecho, Usinagem,
};

fn conferir(nome: &str, receita: &Receita) {
    let g = gerar_simples(receita, &[]);
    let json = serde_json::to_string_pretty(&g).expect("json") + "\n";
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(format!("{nome}.json"));
    if std::env::var_os("ATUALIZAR_DADOS").is_some() {
        std::fs::write(&caminho, &json).expect("gravar");
    }
    let gravado = std::fs::read_to_string(&caminho)
        .unwrap_or_else(|_| panic!("falta {}; rode com ATUALIZAR_DADOS=1", caminho.display()));
    assert!(
        gravado == json,
        "o resultado de {nome} mudou; confira e regrave com ATUALIZAR_DADOS=1"
    );
    // A mesma entrada gera a mesma saída byte a byte.
    let de_novo = serde_json::to_string_pretty(&gerar_simples(receita, &[])).expect("json") + "\n";
    assert_eq!(de_novo, json);
}

#[test]
fn balcao_gravado() {
    conferir(
        "balcao",
        &balcao(&materiais_partida(), &ferragens_partida()),
    );
}

#[test]
fn aereo_gravado() {
    conferir("aereo", &aereo(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn torre_gravado() {
    conferir("torre", &torre(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn gaveteiro_gravado() {
    conferir(
        "gaveteiro",
        &gaveteiro(&materiais_partida(), &ferragens_partida(), id(CORREDICA)),
    );
}

#[test]
fn balcao_misto_gravado() {
    conferir(
        "balcao_misto",
        &balcao_misto(&materiais_partida(), &ferragens_partida(), id(CORREDICA)),
    );
}

#[test]
fn aereo_basculante_gravado() {
    conferir(
        "aereo_basculante",
        &aereo_basculante(&materiais_partida(), &ferragens_partida()),
    );
}

#[test]
fn nicho_gravado() {
    conferir("nicho", &nicho(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn balcao_de_pia_gravado() {
    conferir(
        "balcao_de_pia",
        &balcao_de_pia(&materiais_partida(), &ferragens_partida()),
    );
}

/// Os cinco pontos de partida novos saem sem pendência e com as peças esperadas, conferidas à
/// mão: o gaveteiro de 600 × 720 com 3 frentes 1 : 1 : 2, o misto com uma porta e 3 gavetas
/// lado a lado, o basculante e o nicho sem prateleira, o balcão de pia sem prateleira.
#[test]
fn pontos_de_partida_novos_tem_as_pecas_esperadas() {
    let m = materiais_partida();
    let f = ferragens_partida();
    let contar = |g: &chapas::Geracao, papel: Papel| {
        g.chapas.iter().filter(|c| c.chapa.papel == papel).count()
    };

    let g = gerar_simples(&gaveteiro(&m, &f, id(CORREDICA)), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(contar(&g, Papel::FrenteGaveta), 3);
    assert_eq!(contar(&g, Papel::LateralGaveta), 6);
    assert_eq!(contar(&g, Papel::Porta), 0);
    assert_eq!(contar(&g, Papel::PrateleiraRegulavel), 0);
    let alturas: Vec<_> = (0..3u16)
        .map(|i| chapa(&g, Papel::FrenteGaveta, i))
        .map(|c| (c.comprimento.min(c.largura), c.comprimento.max(c.largura)))
        .collect();
    // Largura da frente: 600 − 2 · 1,5 de borda; a altura da última é o dobro das outras
    // (menos o arredondamento).
    assert!(
        alturas.iter().all(|(_, mais)| *mais == mm(597.0)),
        "{alturas:?}"
    );
    let h: Vec<Medida> = alturas.iter().map(|(menos, _)| *menos).collect();
    assert_eq!(h[0], h[1]);
    assert!((i64::from(h[2].um()) - 2 * i64::from(h[0].um())).abs() <= 3_000);

    let g = gerar_simples(&balcao_misto(&m, &f, id(CORREDICA)), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(contar(&g, Papel::Porta), 1);
    assert_eq!(contar(&g, Papel::FrenteGaveta), 3);
    assert_eq!(contar(&g, Papel::Divisoria), 1);
    assert_eq!(contar(&g, Papel::PrateleiraRegulavel), 1);

    let g = gerar_simples(&aereo_basculante(&m, &f), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(contar(&g, Papel::Porta), 1);
    assert_eq!(contar(&g, Papel::PrateleiraRegulavel), 0);

    let g = gerar_simples(&nicho(&m, &f), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(contar(&g, Papel::Porta), 0);
    assert_eq!(contar(&g, Papel::PrateleiraRegulavel), 0);
    assert!(contar(&g, Papel::Fundo) == 1);

    let g = gerar_simples(&balcao_de_pia(&m, &f), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(contar(&g, Papel::Porta), 2);
    assert_eq!(contar(&g, Papel::PrateleiraRegulavel), 0);
    // Decisão F4: o balcão de pia nasce sem fundo.
    assert_eq!(contar(&g, Papel::Fundo), 0);
}

#[test]
fn exemplo_da_especificacao_gravado() {
    conferir("exemplo_especificacao", &exemplo_especificacao());
}

/// A lista de corte do balcão 800 conferida à mão (comprimento × largura × espessura).
#[test]
fn lista_de_corte_do_balcao_800() {
    let g = gerar_simples(&balcao(&materiais_partida(), &ferragens_partida()), &[]);
    let esperado = "\
nó 0 / lateral esquerda / 0                   720 mm × 560 mm × 15 mm
nó 0 / lateral direita / 0                    720 mm × 560 mm × 15 mm
nó 0 / base / 0                               770 mm × 560 mm × 15 mm
nó 0 / travessa frontal / 0                   770 mm × 80 mm × 15 mm
nó 0 / travessa traseira / 0                  770 mm × 80 mm × 15 mm
nó 0 / fundo / 0                              784 mm × 704 mm × 6 mm
nó 0 / rodapé / 0                             800 mm × 100 mm × 18 mm
nó 1 / prateleira regulável / 0               768 mm × 515,8 mm × 15 mm
nó 2 / porta / 0                              717 mm × 397 mm × 18 mm
nó 2 / porta / 1                              717 mm × 397 mm × 18 mm
";
    assert_eq!(lista_de_corte(&g), esperado);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    // 2 junções de 560 (3 minifix + 3 cavilhas cada); 4 de travessa, curtas (80 mm): a
    // frontal com o par minifix + cavilha centralizado, a traseira só com o minifix no meio
    // (a cavilha do par cairia no rasgo do fundo); 4 suportes, 2 portas × 2 dobradiças,
    // 2 puxadores.
    assert_eq!(g.ferragens.len(), 12 + (2 + 2 + 1 + 1) + 4 + 4 + 2);
    // Fundo: 800 − 2·15 + 2·(8 − 1) = 784; altura 720 − 2·15 + 2·7 = 704.
    let fundo = chapa(&g, Papel::Fundo, 0);
    assert_eq!(fundo.comprimento, mm(784.0));
}

/// A lista de corte do aéreo 800 × 700 × 350 conferida à mão (achado 15 da revisão).
///
/// - Laterais na altura toda: 700 × 350. Base e tampo entre as laterais: 800 − 2·15 = 770.
/// - Fundo em rasgo de 8 com 1 de folga: 770 + 2·7 = 784; 700 − 2·15 + 2·7 = 684.
/// - Prateleira regulável: 770 − 2·1 (folga lateral) = 768; da frente recuada 20 até a face
///   da frente do fundo (325,8; folga de fundo zero): 305,8.
/// - Par de portas, sobreposição total com 1,5 de borda: 800 − 2·1,5 − 3 (entre portas) =
///   794, 397 cada; altura 700 − 2·1,5 = 697.
#[test]
fn lista_de_corte_do_aereo() {
    let g = gerar_simples(&aereo(&materiais_partida(), &ferragens_partida()), &[]);
    let esperado = "\
nó 0 / lateral esquerda / 0                   700 mm × 350 mm × 15 mm
nó 0 / lateral direita / 0                    700 mm × 350 mm × 15 mm
nó 0 / base / 0                               770 mm × 350 mm × 15 mm
nó 0 / tampo / 0                              770 mm × 350 mm × 15 mm
nó 0 / fundo / 0                              784 mm × 684 mm × 6 mm
nó 1 / prateleira regulável / 0               768 mm × 305,8 mm × 15 mm
nó 2 / porta / 0                              697 mm × 397 mm × 18 mm
nó 2 / porta / 1                              697 mm × 397 mm × 18 mm
";
    assert_eq!(lista_de_corte(&g), esperado);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    // Dobradiças: porta de 697 (até 900: 2), a 100 das pontas: 100 e 597.
    let mut dobradicas: Vec<_> = g
        .ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Dobradica)
        })
        .map(|f| f.ferragem.posicao)
        .collect();
    dobradicas.sort();
    assert_eq!(dobradicas, vec![mm(100.0), mm(100.0), mm(597.0), mm(597.0)]);
    // Suportes: coluna da frente a 37 (a frente da prateleira está a 20; 20 + 8 < 37), a de
    // trás a 37 do fundo da prateleira: 325,8 − 37 = 288,8.
    let mut suportes: Vec<_> = g
        .ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Suporte)
        })
        .map(|f| f.ferragem.posicao)
        .collect();
    suportes.sort();
    suportes.dedup();
    assert_eq!(suportes, vec![mm(37.0), mm(288.8)]);
}

/// A torre tem 5 dobradiças na porta de 2097 (acima de 2000 mm na tabela de fábrica), as
/// extremas a 100 das pontas e as do meio distribuídas por igual: passo (1997 − 100) / 4 =
/// 474,25, arredondado ao décimo (achado 15 da revisão).
#[test]
fn torre_tem_5_dobradicas_nas_alturas_certas() {
    let g = gerar_simples(&torre(&materiais_partida(), &ferragens_partida()), &[]);
    assert_eq!(chapa(&g, Papel::Porta, 0).comprimento, mm(2097.0));
    let mut alturas: Vec<_> = g
        .ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Dobradica)
        })
        .map(|f| f.ferragem.posicao)
        .collect();
    alturas.sort();
    assert_eq!(
        alturas,
        vec![mm(100.0), mm(574.3), mm(1048.5), mm(1522.8), mm(1997.0)]
    );
}

/// Medidas do exemplo da especificação conferidas (achado 15 da revisão).
#[test]
fn medidas_do_exemplo_da_especificacao() {
    let g = gerar_simples(&exemplo_especificacao(), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let caixa = |papel: Papel, i: u16| caixa_envolvente(chapa(&g, papel, i)).expect("caixa");

    // Frentes de gaveta 140, 140 e a sobra 431; com as 2 folgas de 3 somam 717 (720 menos a
    // borda de 1,5 em cima e embaixo).
    let frentes: Vec<_> = (0..3)
        .map(|i| chapa(&g, Papel::FrenteGaveta, i).comprimento)
        .collect();
    assert_eq!(frentes, vec![mm(140.0), mm(140.0), mm(431.0)]);
    let (f0, f1, f2) = (
        caixa(Papel::FrenteGaveta, 0),
        caixa(Papel::FrenteGaveta, 1),
        caixa(Papel::FrenteGaveta, 2),
    );
    let folga_a = f0.min_em(Eixo::Z) - f1.max_em(Eixo::Z);
    let folga_b = f1.min_em(Eixo::Z) - f2.max_em(Eixo::Z);
    assert_eq!((folga_a, folga_b), (mm(3.0), mm(3.0)));
    assert_eq!(
        frentes.iter().fold(Medida::ZERO, |a, b| a + *b) + folga_a + folga_b,
        mm(717.0)
    );

    // Par de portas: 385,8 + 385,7 (a sobra do décimo vai para a primeira), 3 entre elas.
    let (p0, p1) = (caixa(Papel::Porta, 0), caixa(Papel::Porta, 1));
    assert_eq!(chapa(&g, Papel::Porta, 0).largura, mm(385.8));
    assert_eq!(chapa(&g, Papel::Porta, 1).largura, mm(385.7));
    assert_eq!(p1.min_em(Eixo::X) - p0.max_em(Eixo::X), mm(3.0));

    // Caixa da gaveta: fundo de 374,6 de largura (por fora das laterais da gaveta) e laterais
    // de 500, o comprimento da corrediça.
    assert_eq!(chapa(&g, Papel::FundoGaveta, 0).comprimento, mm(374.6));
    assert_eq!(chapa(&g, Papel::LateralGaveta, 0).comprimento, mm(500.0));
    let corredicas: Vec<_> = g
        .ferragens
        .iter()
        .filter(|f| {
            f.ferragem
                .chave()
                .is_some_and(|k| k.tipo == TipoFerragem::Corredica)
        })
        .collect();
    assert_eq!(corredicas.len(), 6);
    for f in &corredicas {
        assert_eq!(f.ferragem.comprimento_nominal, Some(mm(500.0)));
        // Os furos da corrediça na caixa e na gaveta ficam na mesma altura (no móvel).
        let alturas = |chapa_id: Id<Chapa>| -> Vec<Medida> {
            let c = g
                .chapas
                .iter()
                .find(|c| c.id == chapa_id)
                .expect("chapa da corrediça");
            let geo = ChapaNoEspaco::de_chapa(&c.chapa).expect("geometria");
            let mut z: Vec<Medida> = c
                .chapa
                .usinagens
                .iter()
                .filter_map(|u| match u {
                    Usinagem::Furo {
                        face, x, y, origem, ..
                    } if *origem == OrigemUsinagem::Ferragem(f.id) => {
                        Some(geo.ponto_da_face(*face, *x, *y)[Eixo::Z.indice()])
                    }
                    _ => None,
                })
                .collect();
            z.sort();
            z.dedup();
            z
        };
        let na_caixa = alturas(f.ferragem.chapas[0]);
        let na_gaveta = alturas(f.ferragem.chapas[1]);
        assert!(!na_caixa.is_empty() && !na_gaveta.is_empty());
        assert_eq!(
            na_caixa,
            na_gaveta,
            "{}",
            f.ferragem.chave().expect("chave")
        );
    }
}

/// A versão do motor anda junto com os resultados gravados (achado 19 da revisão): o arquivo
/// `versao_motor.json` guarda a `VERSAO_MOTOR` e a impressão (FNV-1a de 64 bits) de cada
/// resultado gravado. Resultado que muda sem mudar a versão quebra este teste: ou a mudança
/// sobe a `VERSAO_MOTOR` (móveis gravados passam a ser de motor anterior, `CH019`), ou, antes
/// do primeiro lançamento, é regravada de propósito com `ATUALIZAR_DADOS=1`.
///
/// **Regra depois do primeiro lançamento:** toda mudança num resultado gravado exige subir a
/// `VERSAO_MOTOR` no mesmo commit. Regravar com `ATUALIZAR_DADOS=1` sem subir a versão deixa
/// este teste verde (o mesmo comando regrava as impressões), mas os móveis já gravados pelos
/// clientes passariam a ser recalculados de outro jeito sem o aviso `CH019`; a revisão do
/// commit precisa conferir isso.
#[test]
fn versao_do_motor_anda_com_os_resultados_gravados() {
    let dados = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dados");
    let mut impressoes = serde_json::Map::new();
    for nome in [
        "aereo",
        "aereo_basculante",
        "balcao",
        "balcao_de_pia",
        "balcao_misto",
        "exemplo_especificacao",
        "gaveteiro",
        "nicho",
        "torre",
    ] {
        let bytes = std::fs::read(dados.join(format!("{nome}.json"))).expect("resultado gravado");
        impressoes.insert(
            nome.into(),
            serde_json::Value::String(format!("{:016x}", fnv1a_64(&bytes))),
        );
    }
    let atual = serde_json::json!({
        "versao_motor": chapas::VERSAO_MOTOR,
        "impressoes": impressoes,
    });
    let caminho = dados.join("versao_motor.json");
    if std::env::var_os("ATUALIZAR_DADOS").is_some() {
        let texto = serde_json::to_string_pretty(&atual).expect("json") + "\n";
        std::fs::write(&caminho, texto).expect("gravar");
    }
    let gravado: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&caminho)
            .unwrap_or_else(|_| panic!("falta {}; rode com ATUALIZAR_DADOS=1", caminho.display())),
    )
    .expect("json");
    assert_eq!(
        gravado["versao_motor"], atual["versao_motor"],
        "a VERSAO_MOTOR mudou: regrave os resultados com ATUALIZAR_DADOS=1"
    );
    assert_eq!(
        gravado["impressoes"],
        atual["impressoes"],
        "os resultados gravados mudaram com a mesma VERSAO_MOTOR ({}): suba a versão do motor ou, \
         se a mudança é intencional e anterior ao lançamento, regrave com ATUALIZAR_DADOS=1",
        chapas::VERSAO_MOTOR
    );
}

/// Um canto de L ou de U: a virada, quem passa, o tipo e a régua em mm.
fn canto(virada: Lado, passa: Passa, tipo: TipoDeCanto, regua: f64) -> Canto {
    Canto {
        virada,
        passa,
        tipo,
        regua: mm(regua),
    }
}

/// Muda os nós de um trecho (e os de cobertura) para um deslocamento, para juntar trechos.
fn renumerar_trecho(t: &Trecho, desloc: u32) -> Trecho {
    fn anda(v: &mut serde_json::Value, d: u32) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if k == "no"
                        && let Some(n) = x.as_u64()
                    {
                        *x = serde_json::Value::from(n + u64::from(d));
                    } else if k == "cobre"
                        && let Some(a) = x.as_array_mut()
                    {
                        for e in a.iter_mut() {
                            if let Some(n) = e.as_u64() {
                                *e = serde_json::Value::from(n + u64::from(d));
                            }
                        }
                    } else {
                        anda(x, d);
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|e| anda(e, d)),
            _ => {}
        }
    }
    let mut v = serde_json::to_value(t).unwrap();
    anda(&mut v, desloc);
    serde_json::from_value(v).unwrap()
}

/// Junta trechos de partida (um por receita) num móvel com os cantos dados.
fn juntar(trechos: Vec<Receita>, cantos: Vec<Canto>) -> Receita {
    let mut r = trechos[0].clone();
    r.trechos = trechos
        .iter()
        .enumerate()
        .map(|(i, x)| renumerar_trecho(&x.trechos[0], 1000 * i as u32))
        .collect();
    r.cantos = cantos;
    r.proximo_no = 1000 * r.trechos.len() as u32 + 500;
    r
}

/// O L cego de partida: dois balcões, o de A chega à parede; régua de 50 mm.
fn l_cego() -> Receita {
    let (m, f) = (materiais_partida(), ferragens_partida());
    juntar(
        vec![
            chapas::pontos_de_partida::balcao(&m, &f),
            chapas::pontos_de_partida::balcao(&m, &f),
        ],
        vec![canto(
            Lado::Esquerda,
            Passa::Primeiro,
            TipoDeCanto::Cego,
            50.0,
        )],
    )
}

/// O L aberto de partida: dois aéreos (o canto aberto pede aéreos compatíveis); régua de 50 mm.
fn l_aberto() -> Receita {
    let (m, f) = (materiais_partida(), ferragens_partida());
    juntar(
        vec![
            chapas::pontos_de_partida::aereo(&m, &f),
            chapas::pontos_de_partida::aereo(&m, &f),
        ],
        vec![canto(
            Lado::Direita,
            Passa::Primeiro,
            TipoDeCanto::Aberto,
            50.0,
        )],
    )
}

/// O U cego de partida: três aéreos, o do meio passa nos dois cantos; régua de 40 mm.
fn u_cego() -> Receita {
    let (m, f) = (materiais_partida(), ferragens_partida());
    juntar(
        vec![
            chapas::pontos_de_partida::aereo(&m, &f),
            chapas::pontos_de_partida::aereo(&m, &f),
            chapas::pontos_de_partida::aereo(&m, &f),
        ],
        vec![
            canto(Lado::Esquerda, Passa::Segundo, TipoDeCanto::Cego, 40.0),
            canto(Lado::Direita, Passa::Primeiro, TipoDeCanto::Cego, 40.0),
        ],
    )
}

/// O U aberto de partida: três aéreos com os dois cantos abertos; régua de 40 mm.
fn u_aberto() -> Receita {
    let (m, f) = (materiais_partida(), ferragens_partida());
    juntar(
        vec![
            chapas::pontos_de_partida::aereo(&m, &f),
            chapas::pontos_de_partida::aereo(&m, &f),
            chapas::pontos_de_partida::aereo(&m, &f),
        ],
        vec![
            canto(Lado::Esquerda, Passa::Segundo, TipoDeCanto::Aberto, 40.0),
            canto(Lado::Direita, Passa::Primeiro, TipoDeCanto::Aberto, 40.0),
        ],
    )
}

// Identidade com o motor 10 (G2): os L e o U de partida sem tamponamento têm os mesmos resultados
// gravados em b6849b4 (gerados lá, com estes mesmos construtores). Receita sem tamponamento gera
// bit a bit igual ao motor 10.

#[test]
fn l_cego_com_regua_50_gravado_como_no_motor_10() {
    conferir("l_cego", &l_cego());
}

#[test]
fn l_aberto_gravado_como_no_motor_10() {
    conferir("l_aberto", &l_aberto());
}

#[test]
fn u_cego_gravado_como_no_motor_10() {
    conferir("u_cego", &u_cego());
}

#[test]
fn u_aberto_gravado_como_no_motor_10() {
    conferir("u_aberto", &u_aberto());
}
