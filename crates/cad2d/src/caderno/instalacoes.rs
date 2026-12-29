//! Folhas de instalação do caderno (E3): Luz, Força, Dados e TV e Hidráulica. Substituem a folha
//! "Pontos" de cada nível: sai uma folha por conteúdo que tem ponto no nível (o quadro não conta).
//!
//! O que cada folha mostra é `ConteudoDaPlanta::mostra_ponto` (em `modelo`). Aqui ficam a ordem das
//! folhas, o nome delas, a prancha em que cada ponto cai nas pendências e a caixa da vista, que mede
//! o rótulo alinhado à esquerda.

use modelo::{
    ConteudoDaPlanta, DefinicaoDeVista, EscalaDaVista, EscopoDaVista, Forma2D, Id, Nivel, Projeto,
    TipoDaVista, TipoDePonto,
};

use super::{
    Documento2D, VistaPlanejada, caixa_do_documento, nome_do_nivel, pontos_do_nivel,
    prancha_da_planta,
};
use crate::vistas::EtiquetasDeComodo;
use crate::vistas::rotulos::caixa_girada;

/// Ordem das folhas de instalação no caderno: luz, força, dados e TV (só com a opção ligada) e
/// hidráulica.
const ORDEM: [ConteudoDaPlanta; 4] = [
    ConteudoDaPlanta::Luz,
    ConteudoDaPlanta::Forca,
    ConteudoDaPlanta::DadosETv,
    ConteudoDaPlanta::Hidraulica,
];

/// Nome da folha no caderno, que começa o nome da prancha e da vista. Os conteúdos que não são folha
/// de instalação ficam com o nome de hoje, "Pontos".
pub(super) fn nome_da_folha(conteudo: ConteudoDaPlanta) -> &'static str {
    match conteudo {
        ConteudoDaPlanta::Luz => "Luz",
        ConteudoDaPlanta::Forca => "Força",
        ConteudoDaPlanta::DadosETv => "Dados e TV",
        ConteudoDaPlanta::Hidraulica => "Hidráulica",
        ConteudoDaPlanta::SemMoveis
        | ConteudoDaPlanta::DemolirEConstruir
        | ConteudoDaPlanta::Pontos => "Pontos",
    }
}

/// As folhas de instalação do nível, na ordem de `ORDEM`. Sai a folha que tem ao menos um ponto do
/// nível que ela mostra; o quadro (QD) não conta para isso. Dados e TV só saem com a opção ligada.
pub(super) fn folhas_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
) -> Vec<ConteudoDaPlanta> {
    let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
    let pontos = pontos_do_nivel(projeto, nivel);
    ORDEM
        .into_iter()
        .filter(|conteudo| {
            if *conteudo == ConteudoDaPlanta::DadosETv && !dados_em_folha {
                return false;
            }
            pontos.iter().any(|pt| {
                !matches!(pt.tipo, TipoDePonto::Quadro)
                    && conteudo.mostra_ponto(pt.tipo, dados_em_folha)
            })
        })
        .collect()
}

/// As vistas de instalação de um nível, uma por folha de `folhas_do_nivel`. A etiqueta, o escopo e a
/// escala são os de antes da E3; só o nome e o conteúdo mudam. `sufixo` é o de "Pontos" de hoje:
/// " - Térreo", ou vazio quando o projeto não tem nível.
pub(super) fn vistas_de_instalacoes(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    sufixo: &str,
    escala: EscalaDaVista,
) -> Vec<VistaPlanejada> {
    folhas_do_nivel(projeto, nivel)
        .into_iter()
        .map(|conteudo| VistaPlanejada {
            etiquetas: EtiquetasDeComodo::Caderno,
            definicao: DefinicaoDeVista {
                nome: format!("{}{sufixo}", nome_da_folha(conteudo)),
                tipo: TipoDaVista::PlantaDoCaderno {
                    escopo: EscopoDaVista::Nivel { nivel },
                    conteudo,
                },
                escala,
            },
        })
        .collect()
}

/// A prancha em que um ponto do tipo `tipo`, no nível `nivel`, aparece (cita na pendência de altura).
/// Quadro: a primeira folha do nível que o leva (luz, força, dados e TV); sem nenhuma, a planta do
/// nível. Sem nível no projeto, o nome vem sem sufixo. Nível que não existe: a planta do nível.
pub(super) fn prancha_do_ponto(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    tipo: TipoDePonto,
) -> String {
    let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
    let folha = if matches!(tipo, TipoDePonto::Quadro) {
        folhas_do_nivel(projeto, nivel)
            .into_iter()
            .find(|c| *c != ConteudoDaPlanta::Hidraulica)
    } else {
        ORDEM
            .into_iter()
            .find(|c| c.mostra_ponto(tipo, dados_em_folha))
    };
    let Some(folha) = folha else {
        return prancha_da_planta(projeto, nivel);
    };
    let nome = nome_da_folha(folha);
    if projeto.niveis().iter().next().is_none() {
        return nome.to_owned();
    }
    match nivel.filter(|n| projeto.obter(*n).is_some()) {
        Some(n) => format!("{nome} - {}", nome_do_nivel(projeto, n)),
        None => prancha_da_planta(projeto, nivel),
    }
}

/// A caixa da vista para a folha: `caixa_do_documento`, somada à caixa real dos rótulos alinhados à
/// esquerda nas folhas de instalação. O rótulo sai a partir do ponto de inserção, e não centrado nele;
/// a conta centrada de `caixa_do_documento` não cobre a frase inteira.
pub(super) fn caixa_da_vista(doc: &Documento2D, tipo: &TipoDaVista) -> Option<[f64; 4]> {
    let mut caixa = caixa_do_documento(doc);
    if !esta_folha_de_instalacao(tipo) {
        return caixa;
    }
    for e in &doc.modelo {
        let Forma2D::Texto(t) = &e.forma else {
            continue;
        };
        if t.alinhamento_h != 0 {
            continue;
        }
        // Meia largura do texto, na direção do eixo do texto (`caixa_girada` mede a partir do centro).
        let meia = t.valor.chars().count().max(1) as f64 * t.altura * 0.62 * 0.5;
        let (sen, cos) = t.rotacao.to_radians().sin_cos();
        let centro = (t.posicao.x + cos * meia, t.posicao.y + sen * meia);
        let texto = caixa_girada(centro, &t.valor, t.altura, 0.0, t.rotacao);
        caixa = Some(match caixa {
            None => texto,
            Some(c) => uniao(c, texto),
        });
    }
    caixa
}

fn esta_folha_de_instalacao(tipo: &TipoDaVista) -> bool {
    matches!(
        tipo,
        TipoDaVista::PlantaDoCaderno {
            conteudo: ConteudoDaPlanta::Luz
                | ConteudoDaPlanta::Forca
                | ConteudoDaPlanta::DadosETv
                | ConteudoDaPlanta::Hidraulica,
            ..
        }
    )
}

/// A caixa que envolve as duas.
fn uniao(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

#[cfg(test)]
mod testes {
    use super::super::nova_entidade;
    use super::caixa_da_vista;
    use crate::vistas::camadas;
    use modelo::{
        Arco, ConteudoDaPlanta, Documento2D, EscopoDaVista, Forma2D, Linha, Texto, TipoDaVista,
        Vetor3D,
    };

    fn tipo_planta(conteudo: ConteudoDaPlanta) -> TipoDaVista {
        TipoDaVista::PlantaDoCaderno {
            escopo: EscopoDaVista::Nivel { nivel: None },
            conteudo,
        }
    }

    fn doc_com(formas: Vec<(&str, Forma2D)>) -> Documento2D {
        let mut doc = Documento2D::novo();
        for (k, (camada, forma)) in formas.into_iter().enumerate() {
            doc.modelo.push(nova_entidade(k as u128 + 1, camada, forma));
        }
        doc
    }

    /// A frase de legenda (alinhada à esquerda, em (100, 200), altura 10 mm) cabe inteira na caixa de
    /// luz: vai de x = 100 até 100 + n·10·0,62. Medida centrada, ela não chegaria a esse x.
    #[test]
    fn frase_inteira_do_rotulo_a_esquerda_cabe_na_caixa_da_luz() {
        let frase = "Planta orientativa de pontos. Não substitui o projeto elétrico.";
        let doc = doc_com(vec![(
            camadas::TEXTO,
            Forma2D::Texto(Texto {
                posicao: Vetor3D::novo(100.0, 200.0, 0.0),
                altura: 10.0,
                valor: frase.to_owned(),
                alinhamento_h: 0,
                alinhamento_v: 2,
                ..Default::default()
            }),
        )]);
        let caixa = caixa_da_vista(&doc, &tipo_planta(ConteudoDaPlanta::Luz)).expect("caixa");
        let fim = 100.0 + frase.chars().count() as f64 * 10.0 * 0.62;
        assert!(
            caixa[0] <= 100.0 && caixa[2] >= fim,
            "caixa {caixa:?} não cobre [100, {fim}]"
        );
    }

    /// Fora das folhas de instalação, a caixa é a de sempre (texto centrado, como em
    /// `caixa_do_documento`).
    #[test]
    fn texto_de_outra_planta_segue_medido_centrado() {
        let frase = "Planta orientativa de pontos. Não substitui o projeto elétrico.";
        let doc = doc_com(vec![(
            camadas::TEXTO,
            Forma2D::Texto(Texto {
                posicao: Vetor3D::novo(100.0, 200.0, 0.0),
                altura: 10.0,
                valor: frase.to_owned(),
                alinhamento_h: 0,
                alinhamento_v: 2,
                ..Default::default()
            }),
        )]);
        let caixa = caixa_da_vista(&doc, &tipo_planta(ConteudoDaPlanta::SemMoveis)).expect("caixa");
        let meia = frase.chars().count() as f64 * 10.0 * 0.62 * 0.5;
        assert!((caixa[2] - (100.0 + meia)).abs() < 1e-6, "{caixa:?}");
    }

    /// Eletroduto de 5000 mm com flecha 600: o arco passa por (2500, 600), raio 5508,3333, centro
    /// (2500, -4908,3333). A caixa do trecho vai de x 0 a 5000 e de y 0 a 600. A medida do círculo inteiro
    /// daria y de -10416 a 600, e a caixa cresceria mais de 10 m.
    #[test]
    fn arco_do_eletroduto_mede_o_trecho_e_nao_o_circulo() {
        let inicio = 4908.3333f64.atan2(2500.0).to_degrees();
        let fim = 4908.3333f64.atan2(-2500.0).to_degrees();
        let arco = || Arco {
            centro: Vetor3D::novo(2500.0, -4908.3333, 0.0),
            raio: 5508.3333,
            angulo_inicio: inicio,
            angulo_fim: fim,
        };
        let reta = || Linha {
            inicio: Vetor3D::novo(0.0, 0.0, 0.0),
            fim: Vetor3D::novo(5000.0, 0.0, 0.0),
        };
        let so_reta = caixa_da_vista(
            &doc_com(vec![(camadas::PAREDE, Forma2D::Linha(reta()))]),
            &tipo_planta(ConteudoDaPlanta::SemMoveis),
        )
        .expect("caixa da reta");
        let com_arco = caixa_da_vista(
            &doc_com(vec![
                (camadas::PAREDE, Forma2D::Linha(reta())),
                (camadas::ELETRODUTO, Forma2D::Arco(arco())),
            ]),
            &tipo_planta(ConteudoDaPlanta::SemMoveis),
        )
        .expect("caixa com o arco");
        assert!(
            com_arco[3] - so_reta[3] <= 600.0 + 1e-6,
            "o arco cresce mais que a flecha: {com_arco:?} contra {so_reta:?}"
        );
        assert!(
            com_arco[0].abs() < 1e-6 && (com_arco[2] - 5000.0).abs() < 1e-6,
            "{com_arco:?}"
        );
        assert!(com_arco[1].abs() < 0.01, "{com_arco:?}");
        // O arco sozinho, sem a reta: o mesmo trecho, de (0, 0) a (5000, 600).
        let sozinho = crate::documento::caixa_do_arco(&arco());
        assert!(
            sozinho[0].abs() < 0.01
                && sozinho[1].abs() < 0.01
                && (sozinho[2] - 5000.0).abs() < 0.01
                && (sozinho[3] - 600.0).abs() < 0.01,
            "{sozinho:?}"
        );
    }

    /// Giro de porta (camada `AX-ABERTURA-GIRO`) continua medido como o círculo inteiro: centro ± raio.
    #[test]
    fn giro_de_porta_mede_centro_mais_menos_raio_como_antes() {
        let giro = Arco {
            centro: Vetor3D::novo(0.0, 0.0, 0.0),
            raio: 1000.0,
            angulo_inicio: 0.0,
            angulo_fim: 90.0,
        };
        let c = caixa_da_vista(
            &doc_com(vec![(camadas::GIRO, Forma2D::Arco(giro))]),
            &tipo_planta(ConteudoDaPlanta::SemMoveis),
        )
        .expect("caixa do giro");
        assert!(
            (c[0] + 1000.0).abs() < 1e-6
                && (c[1] + 1000.0).abs() < 1e-6
                && (c[2] - 1000.0).abs() < 1e-6
                && (c[3] - 1000.0).abs() < 1e-6,
            "{c:?}"
        );
    }
}
