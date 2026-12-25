//! Listas do painel de pranchas e de vistas (D8, M5b): as linhas que o editor mostra têm de ser as
//! de antes. Um projeto pequeno, com valores escritos à mão, prova o conteúdo; um de 1.000 pranchas
//! e 3.000 vistas prova que cada lista leva menos de 2 s (em debug) numa passada.

use std::time::{Duration, Instant};

use editor::prancha::operacoes::{linhas_das_pranchas, linhas_das_vistas};
use modelo::{
    DefinicaoDeVista, Desenho2D, Entidade2D, EscalaDaVista, EscopoDaVista, Forma2D,
    FormatoDaPrancha, Id, Janela, Orientacao, Prancha, Projeto, SerieDePapel, TipoDaVista,
};

/// Uma vista da lista, sem os campos que o teste não confere: id, nome, escala, tipo, janelas e anotação.
type VistaResumida = (Id<DefinicaoDeVista>, String, u32, &'static str, usize, bool);

fn planta(nome: &str, escala: u32) -> DefinicaoDeVista {
    DefinicaoDeVista::nova(
        nome,
        EscalaDaVista::nova(escala).expect("escala"),
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    )
}

fn prancha(numero: u32, nome: &str) -> Prancha {
    Prancha::nova(
        nome,
        numero,
        FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A3,
            orientacao: Orientacao::Paisagem,
        },
    )
}

fn janela(numero: i32, vista: Option<Id<DefinicaoDeVista>>, estado: i32) -> Entidade2D {
    Entidade2D::nova(Forma2D::Janela(Janela {
        numero,
        vista,
        estado,
        ..Janela::default()
    }))
}

#[test]
fn listas_do_projeto_pequeno_sao_as_de_antes() {
    let mut p = Projeto::novo("Apartamento");
    let ((sala, cozinha), _) = p
        .transacao("montar", |tx| {
            let sala = tx.inserir(planta("Sala", 50));
            let cozinha = tx.inserir(planta("Cozinha", 100));

            // Um: duas janelas ligadas da mesma vista (conta uma vez só).
            let um = tx.criar_prancha(prancha(1, "Um"))?;
            let d_um = tx.garantir_desenho_da_prancha(um)?;
            tx.alterar(d_um, |d: &mut Desenho2D| {
                d.documento.folhas[0]
                    .entidades
                    .push(janela(2, Some(sala), 1));
                d.documento.folhas[0]
                    .entidades
                    .push(janela(3, Some(sala), 1));
            })?;

            // Dois: sem janela nenhuma, só a folha inicial.
            tx.criar_prancha(prancha(2, "Dois"))?;

            // Três: janela da própria folha (número 1, não conta na prancha, mas conta na vista),
            // uma ligada da cozinha e uma desligada (não conta na prancha, conta na vista).
            let tres = tx.criar_prancha(prancha(3, "Três"))?;
            let d_tres = tx.garantir_desenho_da_prancha(tres)?;
            tx.alterar(d_tres, |d: &mut Desenho2D| {
                d.documento.folhas[0]
                    .entidades
                    .push(janela(1, Some(sala), 1));
                d.documento.folhas[0]
                    .entidades
                    .push(janela(2, Some(cozinha), 1));
                d.documento.folhas[0]
                    .entidades
                    .push(janela(4, Some(cozinha), 0));
            })?;

            // A cozinha tem desenho livre (anotação); a sala não.
            tx.garantir_desenho_da_vista(cozinha)?;
            Ok((sala, cozinha))
        })
        .expect("montar o projeto pequeno");

    let pranchas: Vec<(u32, String, String)> = linhas_das_pranchas(&p)
        .into_iter()
        .map(|l| (l.numero, l.nome, l.info))
        .collect();
    assert_eq!(
        pranchas,
        vec![
            (1, "Um".to_owned(), "A3 paisagem · 1 vista".to_owned()),
            (2, "Dois".to_owned(), "A3 paisagem · 0 vistas".to_owned()),
            (3, "Três".to_owned(), "A3 paisagem · 1 vista".to_owned()),
        ]
    );

    // Por nome, sem diferença de maiúsculas: "Cozinha" antes de "Sala".
    let vistas: Vec<VistaResumida> = linhas_das_vistas(&p)
        .into_iter()
        .map(|l| {
            (
                l.id,
                l.nome,
                l.escala.denominador(),
                l.tipo,
                l.janelas,
                l.tem_anotacoes,
            )
        })
        .collect();
    assert_eq!(
        vistas,
        vec![
            (cozinha, "Cozinha".to_owned(), 100, "Planta", 2, true),
            (sala, "Sala".to_owned(), 50, "Planta", 3, false),
        ]
    );
}

#[test]
fn listas_de_mil_pranchas_e_tres_mil_vistas_levam_menos_de_dois_segundos() {
    let mut p = Projeto::novo("Edifício");
    p.transacao("montar", |tx| {
        let mut vistas = Vec::with_capacity(3_000);
        for i in 0..3_000 {
            vistas.push(tx.inserir(planta(&format!("Vista {i:04}"), 50)));
        }
        for n in 0..1_000usize {
            let pr = tx.criar_prancha(prancha(n as u32 + 1, &format!("Prancha {n:04}")))?;
            let d = tx.garantir_desenho_da_prancha(pr)?;
            let tres = &vistas[3 * n..3 * n + 3];
            tx.alterar(d, |d: &mut Desenho2D| {
                for (k, v) in tres.iter().enumerate() {
                    d.documento.folhas[0]
                        .entidades
                        .push(janela(2 + k as i32, Some(*v), 1));
                }
            })?;
        }
        Ok(())
    })
    .expect("montar o projeto grande");

    let inicio = Instant::now();
    let pranchas = linhas_das_pranchas(&p);
    let tempo_pranchas: Duration = inicio.elapsed();
    let inicio = Instant::now();
    let vistas = linhas_das_vistas(&p);
    let tempo_vistas: Duration = inicio.elapsed();
    eprintln!("linhas_das_pranchas (1.000 pranchas): {tempo_pranchas:?}");
    eprintln!("linhas_das_vistas (3.000 vistas): {tempo_vistas:?}");

    assert_eq!(pranchas.len(), 1_000);
    assert_eq!(pranchas[0].numero, 1);
    assert!(pranchas.iter().all(|l| l.info == "A3 paisagem · 3 vistas"));
    assert_eq!(vistas.len(), 3_000);
    assert!(vistas.iter().all(|l| l.janelas == 1 && !l.tem_anotacoes));
    assert!(
        tempo_pranchas < Duration::from_secs(2),
        "{tempo_pranchas:?}"
    );
    assert!(tempo_vistas < Duration::from_secs(2), "{tempo_vistas:?}");
}
