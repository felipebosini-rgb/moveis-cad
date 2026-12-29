//! Testes do segundo cálculo do plano de corte pela porta pública: `planejar` e `conferir_plano`.

use std::time::{Duration, Instant};

use fabricacao::conferencia_do_plano::{DefeitoDoPlano, conferir_plano};
use fabricacao::perfil::ConfigNesting;
use fabricacao::{pecas_do_projeto, perfis_de_fabrica, planejar};
use modelo::{
    Ambiente, Chapa, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial, Transformacao,
    Veio,
};

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

/// Sorteio com xorshift: a mesma semente dá as mesmas peças.
struct Sorteio(u64);

impl Sorteio {
    fn entre(&mut self, a: i64, b: i64) -> i64 {
        let s = &mut self.0;
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        a + (*s % ((b - a + 1) as u64)) as i64
    }
}

/// Um projeto com uma chapa de 18 mm com veio e as peças dadas: (comprimento, largura em mm, veio).
fn projeto_com(pecas: &[(i64, i64, Veio)]) -> Projeto {
    let mut p = Projeto::novo("Plano de corte");
    p.transacao("peças", |tx| {
        let mdf = tx.inserir(Material {
            nome: "MDF com veio 18".into(),
            codigo: "MDF-VEIO-18".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio: true,
                refilo: mm(10.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente,
            nome: "Armário".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        for (i, (c, l, veio)) in pecas.iter().enumerate() {
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: Some(format!("Peça {}", i + 1)),
                origem: Origem::Manual,
                papel: Papel::Base,
                comprimento: mm(*c as f64),
                largura: mm(*l as f64),
                espessura: mm(18.0),
                material: mdf,
                veio: *veio,
                fitas: modelo::Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
        }
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Um projeto de `n` peças sorteadas: 300 a 1200 mm por 200 a 900 mm, veio sorteado.
fn projeto_sorteado(semente: u64, n: usize) -> Projeto {
    let mut g = Sorteio(semente);
    let pecas: Vec<(i64, i64, Veio)> = (0..n)
        .map(|_| {
            let c = g.entre(300, 1200);
            let l = g.entre(200, 900);
            let veio = match g.entre(0, 2) {
                0 => Veio::Indiferente,
                1 => Veio::Comprimento,
                _ => Veio::Largura,
            };
            (c, l, veio)
        })
        .collect();
    projeto_com(&pecas)
}

/// Pedido sorteado (semente 1, 60 peças, chapa com veio). O `planejar` de antes do segundo cálculo
/// (pr3-local, 77aa179) dava 6 chapas para ele, sem informação.
#[test]
fn a_biblioteca_economiza_e_o_plano_passa_na_conferencia() {
    let p = projeto_sorteado(1, 60);
    let perfil = perfis_de_fabrica().remove(0);
    let pecas = pecas_do_projeto(&p, &perfil);
    let plano = planejar(&p, &perfil, &pecas).expect("plano");
    assert!(plano.chapas.len() < 6, "{} chapas", plano.chapas.len());
    assert!(plano.informacoes.is_empty(), "{:?}", plano.informacoes);
    assert!(plano.chapas.iter().all(|c| c.tem_veio), "chapa com veio");
    conferir_plano(&plano, &pecas).expect("o plano passa na conferência");
}

/// Chapas do cálculo de sempre para o pedido de 3.960 peças abaixo: 380. Medido com o segundo cálculo
/// desligado (os limites de `MAX_PECAS` e `MAX_MEDIDAS` trocados só para a medição, depois devolvidos).
const CHAPAS_DE_HOJE: usize = 380;

/// Chapas do cálculo de sempre para `projeto_sorteado(1, 60)` com a fresa de 6 mm e folga de 2 mm: 6.
/// Medido com o segundo cálculo desligado, como `CHAPAS_DE_HOJE`.
const CHAPAS_DE_HOJE_FRESA: usize = 6;

/// Seis módulos de 660 peças cada, com medidas repetidas: 3.960 peças e poucas medidas.
#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: mede velocidade em release")]
fn tres_mil_novecentas_e_sessenta_pecas_em_ate_tres_segundos() {
    let modulos = [
        (1200, 600, Veio::Indiferente),
        (900, 450, Veio::Comprimento),
        (700, 350, Veio::Largura),
        (1000, 500, Veio::Indiferente),
        (800, 400, Veio::Comprimento),
        (600, 300, Veio::Largura),
    ];
    let mut pecas = Vec::with_capacity(3960);
    for (c, l, veio) in modulos {
        for _ in 0..660 {
            pecas.push((c, l, veio));
        }
    }
    let p = projeto_com(&pecas);
    let perfil = perfis_de_fabrica().remove(0);
    let lista = pecas_do_projeto(&p, &perfil);
    let inicio = Instant::now();
    let plano = planejar(&p, &perfil, &lista).expect("plano");
    let tempo = inicio.elapsed();
    eprintln!("TEMPO_K {tempo:?} chapas={}", plano.chapas.len());
    assert!(tempo <= Duration::from_secs(3), "{tempo:?}");
    assert!(plano.informacoes.is_empty(), "{:?}", plano.informacoes);
    // Menos chapas que o cálculo de sempre: sem o segundo cálculo, este teste falha.
    assert!(
        plano.chapas.len() < CHAPAS_DE_HOJE,
        "{} chapas, o de sempre dá {CHAPAS_DE_HOJE}",
        plano.chapas.len()
    );
    conferir_plano(&plano, &lista).expect("o plano passa na conferência");
}

/// A fresa de 6 mm com folga de 2 mm (`plano.nesting`) pela porta pública: o pedido de 60 peças
/// sorteado (semente 1), que o segundo cálculo deixa com menos chapas que o de sempre.
#[test]
fn fresa_pela_porta_publica_gasta_menos_chapas() {
    let p = projeto_sorteado(1, 60);
    let mut perfil = perfis_de_fabrica().remove(0);
    perfil.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: Some(mm(6.0)),
        folga: mm(2.0),
    });
    let pecas = pecas_do_projeto(&p, &perfil);
    let plano = planejar(&p, &perfil, &pecas).expect("plano");
    assert!(
        plano.chapas.len() < CHAPAS_DE_HOJE_FRESA,
        "{} chapas, o de sempre dá {CHAPAS_DE_HOJE_FRESA}",
        plano.chapas.len()
    );
    assert!(plano.informacoes.is_empty(), "{:?}", plano.informacoes);
    conferir_plano(&plano, &pecas).expect("o plano passa na conferência");
    // O arranjo da fresa é livre: se saísse como serra, cairia numa chapa sem corte de ponta a ponta.
    // A cópia com a serra de 8 mm e sem nesting tem de ser recusada por isso.
    let mut copia = plano.clone();
    copia.nesting = None;
    copia.serra = mm(8.0);
    assert!(
        matches!(
            conferir_plano(&copia, &pecas),
            Err(DefeitoDoPlano::SemCorteDePontaAPonta { .. })
        ),
        "o arranjo da fresa não pode sair como serra"
    );
}
