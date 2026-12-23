//! Eletrodoméstico gerado por código em casa de dois pavimentos (I3 do PR 6): o ambiente dele é o do
//! cômodo onde cai o ponto de inserção, senão o da planta na tela, senão o primeiro por ordem (como
//! antes). Na bandeja, trocar o ambiente segue o caminho do móvel: a posição relativa ao piso não muda.

use editor::Sessao;
use editor::planta::QueMostrar;
use modelo::{
    AberturaDaLavadora, Ambiente, Comodo, Id, Nivel, ObjetoMalha, ObjetoParametrico, PontoPlanta,
    TipoParametrico,
};

/// Cota do pavimento superior, em mm.
const COTA_SUPERIOR: f64 = 3000.0;

fn lavadora() -> ObjetoParametrico {
    objetos::padrao(&TipoParametrico::Lavadora {
        abertura: AberturaDaLavadora::Frontal,
    })
}

/// Uma casa com térreo (Sala, cota 0, com cômodo de 0 a 3000 em x) e superior (Lavanderia, cota
/// 3000, com cômodo de 3000 a 4000 em x). Devolve a sessão, a sala e a lavanderia.
fn casa() -> (Sessao, Id<Ambiente>, Id<Ambiente>) {
    let c = casa_completa(0, false, retangulo(3000.0, 0.0, 4000.0, 2000.0));
    (c.s, c.sala, c.lavanderia)
}

/// A casa de dois pavimentos com os parâmetros dos testes: a ordem da sala, se a sala fica sem nível
/// (ela é do nível mais baixo, como na planta, N3) e o contorno do cômodo da lavanderia (com um
/// contorno sobreposto ao da sala, N4).
struct Casa {
    s: Sessao,
    sala: Id<Ambiente>,
    lavanderia: Id<Ambiente>,
    terreo: Id<Nivel>,
    superior: Id<Nivel>,
}

fn casa_completa(
    ordem_sala: u32,
    sala_sem_nivel: bool,
    contorno_lavanderia: Vec<PontoPlanta>,
) -> Casa {
    let mut s = Sessao::nova();
    let (terreo, superior, sala, lavanderia) = s
        .aplicar_no_projeto(|p| {
            p.transacao("dois pavimentos", |tx| {
                let terreo = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: COTA_SUPERIOR,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let superior = tx.inserir(Nivel {
                    nome: "Superior".into(),
                    elevacao: COTA_SUPERIOR,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: Vec::new(),
                });
                let sala = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: ordem_sala,
                    nivel: if sala_sem_nivel { None } else { Some(terreo) },
                    etiquetas: Vec::new(),
                    codigo: 1,
                });
                let lavanderia = tx.inserir(Ambiente {
                    nome: "Lavanderia".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: Some(superior),
                    etiquetas: Vec::new(),
                    codigo: 2,
                });
                tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel: terreo,
                    ambiente: Some(sala),
                    contorno: retangulo(0.0, 0.0, 3000.0, 2000.0),
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                tx.inserir(Comodo {
                    nome: "Lavanderia".into(),
                    nivel: superior,
                    ambiente: Some(lavanderia),
                    contorno: contorno_lavanderia,
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                Ok((terreo, superior, sala, lavanderia))
            })
        })
        .expect("a casa de dois pavimentos");
    Casa {
        s,
        sala,
        lavanderia,
        terreo,
        superior,
    }
}

/// Põe a planta gerada na tela, no nível `nivel` (a tela que o botão Inserir consulta).
fn mostrar_nivel(s: &mut Sessao, nivel: Option<Id<Nivel>>) {
    s.planta_com(|p, _| {
        p.mostrar(QueMostrar::Planta(cad2d::vistas::Escopo::Nivel(nivel)));
    });
}

fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta { x: x0, y: y0 },
        PontoPlanta { x: x1, y: y0 },
        PontoPlanta { x: x1, y: y1 },
        PontoPlanta { x: x0, y: y1 },
    ]
}

/// A altura da base na obra (a cota do piso do ambiente mais a posição relativa).
fn base_na_obra(s: &Sessao, id: Id<ObjetoMalha>) -> f64 {
    let m = s.projeto().malhas().obter(id).expect("o eletro");
    s.projeto().cota_do_ambiente(m.ambiente) + m.posicao.translacao[2]
}

#[test]
fn eletro_com_a_planta_do_superior_na_tela_entra_na_lavanderia() {
    let (mut s, _sala, lavanderia) = casa();
    let id = s
        .inserir_objeto_parametrico_no_ambiente(lavadora(), None, Some(lavanderia))
        .expect("insere");
    let m = s.projeto().malhas().obter(id).unwrap();
    assert_eq!(m.ambiente, lavanderia, "o ambiente da planta na tela");
    assert_eq!(
        base_na_obra(&s, id),
        COTA_SUPERIOR,
        "a base no piso do superior"
    );
    s.projeto().validar().unwrap();
}

#[test]
fn eletro_com_o_ponto_no_comodo_do_superior_entra_la_mesmo_com_a_tela_no_terreo() {
    // O ponto manda: no cômodo da lavanderia (x de 3000 a 4000), mesmo com a planta do térreo na tela.
    let (mut s, sala, lavanderia) = casa();
    let ponto = PontoPlanta {
        x: 3500.0,
        y: 1000.0,
    };
    let id = s
        .inserir_objeto_parametrico_no_ambiente(lavadora(), Some(ponto), Some(sala))
        .expect("insere");
    assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, lavanderia);
    assert_eq!(base_na_obra(&s, id), COTA_SUPERIOR);
    s.projeto().validar().unwrap();
}

#[test]
fn ponto_no_comodo_do_terreo_fica_no_terreo_mesmo_com_o_superior_na_tela() {
    let (mut s, sala, lavanderia) = casa();
    let ponto = PontoPlanta {
        x: 1000.0,
        y: 1000.0,
    };
    let id = s
        .inserir_objeto_parametrico_no_ambiente(lavadora(), Some(ponto), Some(lavanderia))
        .expect("insere");
    assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, sala);
    assert_eq!(base_na_obra(&s, id), 0.0);
}

#[test]
fn sem_ponto_nem_tela_entra_no_primeiro_por_ordem_como_antes() {
    let (mut s, sala, _lavanderia) = casa();
    let id = s
        .inserir_objeto_parametrico(lavadora(), None)
        .expect("insere");
    assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, sala);
}

#[test]
fn bandeja_troca_o_ambiente_do_eletro_com_a_posicao_relativa_e_desfazer() {
    let (mut s, sala, lavanderia) = casa();
    let id = s
        .inserir_objeto_parametrico(lavadora(), None)
        .expect("insere");
    let antes = s.projeto().malhas().obter(id).unwrap().posicao;
    assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, sala);

    assert!(s.mudar_ambiente_do_eletro(id, lavanderia).unwrap());
    let depois = s.projeto().malhas().obter(id).unwrap();
    assert_eq!(depois.ambiente, lavanderia);
    assert_eq!(depois.posicao, antes, "a posição relativa ao piso não muda");
    assert_eq!(base_na_obra(&s, id), COTA_SUPERIOR, "sobe com o pavimento");
    let nome = objetos::nome(&lavadora());
    // N2: a altura segue relativa ao piso; a mensagem diz a que ficou (a base da lavadora é 0).
    assert_eq!(
        s.mensagem(),
        format!("Mudar ambiente de {nome}: base a 0 mm do piso do ambiente")
    );

    assert!(
        !s.mudar_ambiente_do_eletro(id, lavanderia).unwrap(),
        "o mesmo ambiente não faz passo"
    );
    let passo = s.desfazer().expect("há um passo");
    assert_eq!(passo, format!("Mudar ambiente de {nome}"));
    assert_eq!(s.projeto().malhas().obter(id).unwrap().ambiente, sala);
}

#[test]
fn ambiente_da_tela_com_nivel_e_o_do_pavimento_mostrado() {
    // Planta do superior na tela: a lavanderia; a do térreo: a sala (sem ponto, sem cômodo sobreposto).
    let mut c = casa_completa(0, false, retangulo(3000.0, 0.0, 4000.0, 2000.0));
    mostrar_nivel(&mut c.s, Some(c.superior));
    assert_eq!(c.s.ambiente_da_planta_na_tela(), Some(c.lavanderia));
    mostrar_nivel(&mut c.s, Some(c.terreo));
    assert_eq!(c.s.ambiente_da_planta_na_tela(), Some(c.sala));
}

#[test]
fn ambiente_da_tela_com_nivel_sem_ambiente_nao_acha_nada() {
    // Nível sem ambiente nenhum (o pavimento de cima não tem casa): sem ambiente, sem eletro nele.
    let mut c = casa_completa(0, false, retangulo(3000.0, 0.0, 4000.0, 2000.0));
    let vazio =
        c.s.aplicar_no_projeto(|p| {
            p.transacao("nível vazio", |tx| {
                Ok(tx.inserir(Nivel {
                    nome: "Cobertura".into(),
                    elevacao: 6000.0,
                    pe_direito: 2700.0,
                    ordem: 2,
                    etiquetas: Vec::new(),
                }))
            })
        })
        .expect("o nível");
    mostrar_nivel(&mut c.s, Some(vazio));
    assert_eq!(c.s.ambiente_da_planta_na_tela(), None);
}

#[test]
fn ambiente_da_tela_por_ambiente_e_o_proprio() {
    let mut c = casa_completa(0, false, retangulo(3000.0, 0.0, 4000.0, 2000.0));
    c.s.planta_com(|p, _| {
        p.mostrar(QueMostrar::Planta(cad2d::vistas::Escopo::Ambiente(
            c.lavanderia,
        )));
    });
    assert_eq!(c.s.ambiente_da_planta_na_tela(), Some(c.lavanderia));
}

#[test]
fn n3_terreo_na_tela_com_ambiente_sem_nivel_de_ordem_maior_fica_no_terreo() {
    // N3: a sala é do térreo por ser sem nível (como na planta), mesmo com ordem 5, depois da
    // lavanderia (ordem 1, do superior). Antes o eletro ia para o superior, base 3000.
    let mut c = casa_completa(5, true, retangulo(3000.0, 0.0, 4000.0, 2000.0));
    mostrar_nivel(&mut c.s, Some(c.terreo));
    assert_eq!(
        c.s.ambiente_da_planta_na_tela(),
        Some(c.sala),
        "a planta do térreo mostra a sala"
    );
    let da_tela = c.s.ambiente_da_planta_na_tela();
    let id =
        c.s.inserir_objeto_parametrico_no_ambiente(lavadora(), None, da_tela)
            .expect("insere");
    assert_eq!(c.s.projeto().malhas().obter(id).unwrap().ambiente, c.sala);
    assert_eq!(base_na_obra(&c.s, id), 0.0, "a base no piso do térreo");
}

#[test]
fn n4_comodos_sobrepostos_preferem_o_pavimento_da_tela() {
    // N4: o ponto cai nos dois cômodos (o da sala, do térreo, e o da lavanderia, do superior). A
    // escolha segue o pavimento na tela, não a ordem dos ids: com o superior na tela, a lavanderia.
    let ponto = PontoPlanta {
        x: 1000.0,
        y: 1000.0,
    };
    let mut c = casa_completa(0, false, retangulo(0.0, 0.0, 3000.0, 2000.0));
    mostrar_nivel(&mut c.s, Some(c.superior));
    let da_tela = c.s.ambiente_da_planta_na_tela();
    assert_eq!(da_tela, Some(c.lavanderia));
    let id =
        c.s.inserir_objeto_parametrico_no_ambiente(lavadora(), Some(ponto), da_tela)
            .expect("insere");
    assert_eq!(
        c.s.projeto().malhas().obter(id).unwrap().ambiente,
        c.lavanderia
    );
    assert_eq!(base_na_obra(&c.s, id), COTA_SUPERIOR);
}

#[test]
fn n4_com_o_terreo_na_tela_o_comodo_sobreposto_do_terreo_vence() {
    // O mesmo ponto e os mesmos cômodos, com o térreo na tela: a sala, mesmo com ordem maior.
    let ponto = PontoPlanta {
        x: 1000.0,
        y: 1000.0,
    };
    let mut c = casa_completa(5, false, retangulo(0.0, 0.0, 3000.0, 2000.0));
    mostrar_nivel(&mut c.s, Some(c.terreo));
    let da_tela = c.s.ambiente_da_planta_na_tela();
    let id =
        c.s.inserir_objeto_parametrico_no_ambiente(lavadora(), Some(ponto), da_tela)
            .expect("insere");
    assert_eq!(c.s.projeto().malhas().obter(id).unwrap().ambiente, c.sala);
    assert_eq!(base_na_obra(&c.s, id), 0.0);
}
