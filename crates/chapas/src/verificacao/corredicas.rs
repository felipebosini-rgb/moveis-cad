//! Corrediça mais comprida que a profundidade interna (CH008).
//!
//! # Leituras escolhidas
//!
//! - O comprimento conferido é o **nominal gravado na ferragem**
//!   (`FerragemAplicada::comprimento_nominal`, que o motor preenche com o que escolheu: o
//!   maior da faixa da regra que cabe). Ferragem sem ele (manual) usa **a menor corrediça da
//!   regra** (`comprimento_minimo`). É erro quando ele é **mais comprido** que a profundidade
//!   interna. Igual cabe. A folga traseira da regra não entra na conta, para não acusar caso
//!   que ainda se instala.
//! - **Profundidade interna** = profundidade da caixa menos o que o fundo ocupa na traseira:
//!   com fundo em rasgo, o recuo mais a espessura do fundo; com fundo sobreposto, a espessura
//!   do fundo.
//! - Só avalia móvel com receita. No móvel livre a profundidade do móvel não é conhecida (a
//!   direção da profundidade na chapa depende de como o usuário a posicionou).

use modelo::{Fundo, RefObjeto, RegraFuracao};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let espessura_fundo = conf
        .projeto
        .materiais()
        .obter(receita.caixa.material_fundo)
        .and_then(|m| m.espessura())
        .unwrap_or_default();
    let ocupado = match receita.padrao.fundo {
        Fundo::Rasgo { recuo, .. } => i64::from(recuo.um()) + i64::from(espessura_fundo.um()),
        Fundo::Sobreposto => i64::from(espessura_fundo.um()),
    };
    let interna = i64::from(receita.caixa.profundidade.um()) - ocupado;

    let mut ocorrencias = Ocorrencias::default();
    for &(id, ferragem) in &vista.ferragens {
        let Some(item) = conf.item(ferragem) else {
            continue;
        };
        let RegraFuracao::CorredicaTelescopica(regra) = &item.regra else {
            continue;
        };
        let (comprimento, qual) = match ferragem.comprimento_nominal {
            Some(n) => (n, "escolhida"),
            None => (regra.comprimento_minimo, "mais curta da regra"),
        };
        if i64::from(comprimento.um()) <= interna {
            continue;
        }
        let mut objetos = vec![RefObjeto::Ferragem(id)];
        objetos.extend(ferragem.chapas.iter().map(|c| RefObjeto::Chapa(*c)));
        ocorrencias.adicionar(
            objetos,
            format!(
                "A corrediça «{}» {qual} tem {} e a profundidade interna do móvel é {} \
                 (profundidade de {} menos {} do fundo)",
                item.nome,
                mm(comprimento),
                mm_um(interna),
                mm(receita.caixa.profundidade),
                mm_um(ocupado),
            ),
        );
    }
    ocorrencias.emitir(
        saida,
        Codigo::CorredicaMaisCompridaQueAProfundidade,
        vista.id,
        "Aumente a profundidade do móvel ou use uma corrediça mais curta.",
    );
}
