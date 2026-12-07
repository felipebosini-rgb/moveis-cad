//! O título de cada janela de vista da prancha: o **nome da vista** e a **escala** ("ESC. 1:50")
//! escritos embaixo da janela, desenhados na hora (nunca gravados), como o carimbo.
//!
//! Vale para todo tipo de vista (a planta também) e usa o nome que o usuário deu à vista. Com
//! mais de uma escala na folha o carimbo diz "Indicadas" e é este texto que diz a de cada vista
//! (NBR 8196 e 10068). O gerador das vistas verticais escreve um título genérico dentro do
//! desenho dela; na prancha ele fica desligado ([`ParametrosVista::titulo`]
//! (crate::vistas::ParametrosVista)) para não duplicar.
//!
//! # Onde fica
//!
//! Dentro do retângulo da janela, na faixa de baixo que a janela nova já reserva
//! (`FOLGA_INFERIOR_DA_JANELA_MM`, 12 mm): o nome com 3,5 mm de altura e, abaixo dele, a escala com
//! 2,5 mm, os dois centrados na janela. Nome comprido diminui (até 55%) e é cortado com `...`. Janela
//! com menos de 12 mm de altura leva uma linha só ("nome  ESC. 1:n", 2,5 mm); com menos de 5 mm,
//! nada.

use modelo::{
    COR_POR_CAMADA, Camada, Documento2D, ESPESSURA_POR_CAMADA, Entidade2D, Forma2D, Id,
    Propriedades, Texto, Uuid, Vetor3D,
};

use super::carimbo::ajustar_texto;

/// A camada do título das vistas (imprime).
pub(super) const CAMADA_TITULO_DA_VISTA: &str = "AX-TITULO-VISTA";

const ALTURA_DO_NOME: f64 = 3.5;
const ALTURA_DA_ESCALA: f64 = 2.5;
/// Altura da janela a partir da qual o título leva duas linhas.
const ALTURA_PARA_DUAS_LINHAS: f64 = 12.0;
/// Altura mínima da janela para ter título.
const ALTURA_MINIMA: f64 = 5.0;

/// Uma janela que leva título, em mm de papel.
pub(super) struct TituloDeJanela {
    pub centro_x: f64,
    pub y_baixo: f64,
    pub largura: f64,
    pub altura: f64,
    pub nome: String,
    pub escala: String,
}

/// Os textos dos títulos, num documento em mm (o que a moldura também usa).
pub(super) fn desenhar(itens: &[TituloDeJanela], do_desenho: &Documento2D) -> Documento2D {
    let mut doc = Documento2D::novo();
    doc.camadas = do_desenho.camadas.clone();
    doc.estilos_texto = do_desenho.estilos_texto.clone();
    if doc.camada(CAMADA_TITULO_DA_VISTA).is_none() {
        let mut c = Camada::nova(CAMADA_TITULO_DA_VISTA);
        c.cor = 7;
        c.espessura = 18;
        doc.camadas.push(c);
    }
    let mut n: u128 = 0;
    let mut texto = |doc: &mut Documento2D, x: f64, y: f64, altura: f64, valor: &str| {
        if valor.is_empty() {
            return;
        }
        n += 1;
        let p = Vetor3D::novo(x, y, 0.0);
        doc.modelo.push(Entidade2D {
            id: Id::de_uuid(Uuid::from_u128(
                0xA711_0000_0000_0000_0000_0000_0000_0000 + n,
            )),
            comuns: Propriedades {
                camada: CAMADA_TITULO_DA_VISTA.to_owned(),
                cor: COR_POR_CAMADA,
                espessura: ESPESSURA_POR_CAMADA,
                ..Propriedades::default()
            },
            forma: Forma2D::Texto(Texto {
                posicao: p,
                ponto_alinhamento: p,
                altura,
                valor: valor.to_owned(),
                alinhamento_h: 1,
                alinhamento_v: 0,
                ..Texto::default()
            }),
        });
    };
    for t in itens {
        if !(t.altura.is_finite() && t.largura.is_finite() && t.centro_x.is_finite())
            || !t.y_baixo.is_finite()
            || t.altura < ALTURA_MINIMA
            || t.largura < 4.0
        {
            continue;
        }
        let util = t.largura - 2.0;
        if t.altura >= ALTURA_PARA_DUAS_LINHAS {
            let (nome, h) = ajustar_texto(&t.nome, ALTURA_DO_NOME, util);
            texto(&mut doc, t.centro_x, t.y_baixo + 6.5, h, &nome);
            let (escala, h) = ajustar_texto(&t.escala, ALTURA_DA_ESCALA, util);
            texto(&mut doc, t.centro_x, t.y_baixo + 2.5, h, &escala);
        } else {
            let junto = if t.nome.trim().is_empty() {
                t.escala.clone()
            } else {
                format!("{}  {}", t.nome.trim(), t.escala)
            };
            let (linha, h) = ajustar_texto(&junto, ALTURA_DA_ESCALA, util);
            texto(&mut doc, t.centro_x, t.y_baixo + 1.5, h, &linha);
        }
    }
    doc
}
