//! Projeto de demonstração: um balcão e um aéreo gerados pelo motor de chapas. Serve de
//! ponto de partida do programa enquanto o pacote `arquivo` não chega, e para os testes.

use chapas::pontos_de_partida::{FerragensPartida, MateriaisPartida, aereo, balcao};
use chapas::{IdsAleatorios, recalcular_movel};
use modelo::{
    Abertura, Ambiente, Fase, Id, LadoPorta, LadoReferencia, Material, Medida, Movel, Parede,
    PontoPlanta, Projeto, SentidoAbertura, TipoAbertura, TipoMaterial, Transformacao,
};

fn material_chapa(nome: &str, codigo: &str, espessura_mm: i32, cor: [u8; 3]) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::de_decimos(0),
        },
        cor: Some(cor),
        textura: None,
        aparencia: None,
    }
}

/// Um ambiente com um balcão (à esquerda) e um aéreo (à direita, no alto), com as chapas já
/// geradas.
///
/// # Panics
///
/// Só se o motor de chapas recusar os pontos de partida, o que os testes do pacote `chapas`
/// descartam.
pub fn projeto_de_exemplo() -> Projeto {
    let mut projeto = Projeto::novo("Cozinha de exemplo");
    let (mdf, fundo, frente, ambiente) = {
        let ((mdf, fundo, frente, ambiente), _) = projeto
            .transacao("Preparar exemplo", |tx| {
                let mdf = tx.inserir(material_chapa(
                    "MDF Branco 18",
                    "MDF-B18",
                    18,
                    [236, 232, 224],
                ));
                let fundo = tx.inserir(material_chapa(
                    "MDF Branco 6",
                    "MDF-B06",
                    6,
                    [225, 222, 215],
                ));
                let frente = tx.inserir(material_chapa(
                    "MDF Madeirado 18",
                    "MDF-M18",
                    18,
                    [196, 152, 104],
                ));
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Cozinha".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                Ok((mdf, fundo, frente, ambiente))
            })
            .expect("preparar o exemplo");
        (mdf, fundo, frente, ambiente)
    };
    let materiais = MateriaisPartida {
        caixa: mdf,
        fundo,
        frente,
        fita_caixa: None,
        fita_frente: None,
    };
    let ferragens = FerragensPartida::default();
    let mut ids = IdsAleatorios;
    let moveis: [(&str, modelo::Receita, f64, f64); 2] = [
        ("Balcão", balcao(&materiais, &ferragens), 0.0, 0.0),
        ("Aéreo", aereo(&materiais, &ferragens), 900.0, 1500.0),
    ];
    for (nome, receita, x, z) in moveis {
        let (movel, _): (Id<Movel>, _) = projeto
            .transacao(&format!("Inserir {nome}"), |tx| {
                Ok(tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: nome.into(),
                    posicao: Transformacao::translacao(x, 0.0, z),
                    receita: Some(receita),
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                }))
            })
            .expect("inserir móvel");
        recalcular_movel(&mut projeto, movel, &mut ids).expect("gerar as chapas do exemplo");
    }
    projeto
}

/// O projeto de exemplo **com a obra**: a cozinha de [`projeto_de_exemplo`] dentro de quatro paredes
/// (3,60 m por 3,00 m por dentro, paredes de 15 cm com a face de dentro na linha do ambiente), uma
/// porta de 90 cm na parede do fundo, uma janela na parede da direita e outra na da frente. É o
/// que o programa abre e o que as capturas da planta, da elevação, do corte e do detalhe mostram:
/// paredes com hachura de corte, folha e arco da porta, móveis em contorno e cotas automáticas.
///
/// # Panics
///
/// Só se o modelo recusar a obra, o que os testes do pacote descartam.
pub fn projeto_de_exemplo_com_obra() -> Projeto {
    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto
        .ambientes()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("o exemplo tem um ambiente");
    let parede = |de: (f64, f64), ate: (f64, f64)| Parede {
        ambiente,
        inicio: PontoPlanta::novo(de.0, de.1),
        fim: PontoPlanta::novo(ate.0, ate.1),
        espessura: 150.0,
        altura: 2700.0,
        // O eixo é a face esquerda e a parede cresce para a direita: no sentido anti-horário, para
        // fora. A face de dentro fica na linha do ambiente.
        lado_referencia: LadoReferencia::Esquerdo,
        fase: Fase::Existente,
        etiquetas: vec![],
    };
    let (largura, profundidade) = (3600.0, 3000.0);
    let ((sul, leste, norte, _oeste), _) = projeto
        .transacao("Paredes do exemplo", |tx| {
            Ok((
                tx.inserir(parede((0.0, 0.0), (largura, 0.0))),
                tx.inserir(parede((largura, 0.0), (largura, profundidade))),
                tx.inserir(parede((largura, profundidade), (0.0, profundidade))),
                tx.inserir(parede((0.0, profundidade), (0.0, 0.0))),
            ))
        })
        .expect("inserir as paredes do exemplo");
    let abertura =
        |parede: Id<Parede>, tipo, posicao, largura, altura, peitoril, sentido| Abertura {
            parede,
            tipo,
            posicao,
            largura,
            altura,
            peitoril,
            sentido,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
    projeto
        .transacao("Aberturas do exemplo", |tx| {
            // A porta na parede do fundo (norte), abrindo para dentro; as janelas no leste e no sul.
            tx.inserir(abertura(
                norte,
                TipoAbertura::Porta,
                1800.0,
                900.0,
                2100.0,
                0.0,
                Some(SentidoAbertura {
                    dobradica: LadoPorta::Esquerda,
                    abre_para_referencia: true,
                }),
            ));
            tx.inserir(abertura(
                leste,
                TipoAbertura::Janela,
                900.0,
                1500.0,
                1200.0,
                900.0,
                None,
            ));
            tx.inserir(abertura(
                sul,
                TipoAbertura::Janela,
                2000.0,
                1200.0,
                1200.0,
                900.0,
                None,
            ));
            Ok(())
        })
        .expect("inserir as aberturas do exemplo");
    projeto
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn exemplo_tem_moveis_e_chapas() {
        let p = projeto_de_exemplo();
        assert_eq!(p.moveis().len(), 2);
        assert!(p.chapas().len() >= 15, "{} chapas", p.chapas().len());
        p.validar().unwrap();
    }

    #[test]
    fn exemplo_com_obra_tem_paredes_e_aberturas_validas() {
        let p = projeto_de_exemplo_com_obra();
        assert_eq!(p.paredes().len(), 4);
        assert_eq!(p.aberturas().len(), 3);
        assert_eq!(p.moveis().len(), 2);
        p.validar().unwrap();
    }
}
