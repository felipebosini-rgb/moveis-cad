//! A tubulação na parede de frente, sem tela: os textos, o caminho por extenso, as faixas que a vista
//! desenha (em px) e a legenda. A tela só desenha o que sai daqui.
//!
//! As contas são em mm, na face (`x` do canto esquerdo, `y` do piso); as faixas saem em px pela câmera.
//! `linha` é o caminho provável, `ambar` é o trecho que passa da parede (fora da linha), e `texto` vai
//! no meio do trecho que passa ou que falta a medida.

use croqui::elevacao::{
    Face, FaixasDoPonto, FimDoTrecho, LadoDoTrecho, PontoDaFace, TrechoDaFaixa, TrechoNaFace,
    faixas_do_ponto,
};
use modelo::{Id, PontoPlanta};

use crate::croqui_tela::{self as ct, Camera, Tela};
use crate::elevacao_tela::Estimados;
use crate::gesto::Ponto;

/// Título da seção da tubulação, na parede de frente.
pub const TITULO: &str = "A tubulação passa por:";
/// Texto de um campo sem valor digitado.
pub const NAO_INFORMADO: &str = "Não informado";
/// Texto no trecho que passa da parede.
pub const PASSA_DA_PAREDE: &str = "passa da parede?";
/// Texto no trecho que falta a medida.
pub const CURVA_SEM_MEDIDA: &str = "curva: medida?";
/// Aviso quando o ponto passa da parede e a tubulação não foi desenhada.
pub const PONTO_FORA: &str = "O ponto passa da parede: a tubulação não foi desenhada.";
/// Aviso quando o ponto não tem altura e a tubulação não foi desenhada.
pub const SEM_ALTURA: &str = "Sem a altura do ponto, a tubulação não é desenhada.";
/// Legenda quando há alguma faixa desenhada.
pub const LEGENDA_COM_FAIXA: &str = "Faixa tracejada: caminho provável da tubulação, como foi informado. Não fure sem conferir. Sem faixa não quer dizer que está livre.";
/// Legenda quando há ponto, mas nenhuma faixa desenhada.
pub const LEGENDA_SEM_FAIXA: &str = "Sem faixa não quer dizer que está livre.";
/// Os quatro lados, na ordem dos botões.
pub const LADOS: [LadoDoTrecho; 4] = [
    LadoDoTrecho::Cima,
    LadoDoTrecho::Baixo,
    LadoDoTrecho::Esquerda,
    LadoDoTrecho::Direita,
];

/// Botão que põe uma curva no fim de um caminho.
pub const FAZ_CURVA: &str = "Faz curva";
/// Botão que tira a última curva de um caminho.
pub const TIRAR_CURVA: &str = "Tirar curva";
/// Título da escolha do lado da curva.
pub const VIRA_PARA: &str = "Vira para:";
/// Aviso quando a medida digitada não vai de 1 a 100000 mm.
pub const MEDIDA_INVALIDA: &str = "A medida vai de 1 a 100000 mm.";

/// Menor trecho, em mm, que ganha vértice e faixa âmbar. Mais curto que isso, só o texto fica.
const MENOR_TRECHO_MM: f64 = 0.1;

/// Como o trecho que sai de `lado` se diz na frase da tela.
pub fn verbo_do_trecho(lado: LadoDoTrecho) -> &'static str {
    match lado {
        LadoDoTrecho::Cima => "Sobe",
        LadoDoTrecho::Baixo => "Desce",
        LadoDoTrecho::Esquerda => "Vai para a esquerda",
        LadoDoTrecho::Direita => "Vai para a direita",
    }
}

/// Os lados que uma curva pode levar depois de um trecho que sai de `lado`: de cima ou de baixo, o
/// trecho segue para a esquerda ou a direita; de esquerda ou direita, segue para cima ou baixo.
pub fn lados_da_curva(lado: LadoDoTrecho) -> [LadoDoTrecho; 2] {
    match lado {
        LadoDoTrecho::Cima | LadoDoTrecho::Baixo => [LadoDoTrecho::Esquerda, LadoDoTrecho::Direita],
        LadoDoTrecho::Esquerda | LadoDoTrecho::Direita => [LadoDoTrecho::Cima, LadoDoTrecho::Baixo],
    }
}

/// Uma frase sobre uma curva do caminho, na vista. `alerta` marca a curva que ficaria fora da parede.
#[derive(Clone, Debug, PartialEq)]
pub struct NotaDaCurva {
    pub texto: String,
    pub alerta: bool,
}

/// As notas das curvas de cada caminho do ponto, na ordem de `ponto.cano`. Uma nota por trecho que
/// termina em curva, até onde `faixas_do_ponto` vai. Sem altura ou fora da face: uma lista vazia por caminho.
pub fn notas_das_curvas(
    face: &Face,
    ponto: &PontoDaFace,
    estimados: Estimados,
) -> Vec<Vec<NotaDaCurva>> {
    match faixas_do_ponto(face, ponto) {
        FaixasDoPonto::Faixas(caminhos) => caminhos
            .iter()
            .map(|trechos| {
                trechos
                    .iter()
                    .filter_map(|t| nota_do_trecho(face, t, estimados))
                    .collect()
            })
            .collect(),
        FaixasDoPonto::SemAltura | FaixasDoPonto::ForaDaFace => vec![Vec::new(); ponto.cano.len()],
    }
}

/// A nota de um trecho, se ele termina numa curva ou falta a medida dela.
fn nota_do_trecho(face: &Face, t: &TrechoDaFaixa, estimados: Estimados) -> Option<NotaDaCurva> {
    let nota = |texto: String, alerta: bool| Some(NotaDaCurva { texto, alerta });
    match (t.fim, t.curva) {
        (FimDoTrecho::Curva, Some(c)) => {
            let texto = if t.lado.em_pe() {
                format!("curva a {} mm do piso", numero(c))
            } else {
                format!("curva a {} mm do canto esquerdo", numero(c))
            };
            nota(texto, false)
        }
        (FimDoTrecho::Falta, _) => nota(CURVA_SEM_MEDIDA.to_owned(), false),
        (FimDoTrecho::Passa, Some(c)) => {
            let texto = match t.lado {
                LadoDoTrecho::Cima if estimados.pe_direito => format!(
                    "A curva ficaria a {} mm do piso e a altura da parede, {} mm, ainda não foi conferida. Meça a altura.",
                    numero(c),
                    numero(face.pe_direito)
                ),
                LadoDoTrecho::Cima => format!(
                    "A curva ficaria a {} mm do piso e a parede tem {} mm de altura. Confira.",
                    numero(c),
                    numero(face.pe_direito)
                ),
                LadoDoTrecho::Baixo => {
                    format!("A curva ficaria {} mm abaixo do piso. Confira.", numero(-c))
                }
                LadoDoTrecho::Esquerda => {
                    format!(
                        "A curva ficaria {} mm além do canto esquerdo. Confira.",
                        numero(-c)
                    )
                }
                LadoDoTrecho::Direita if estimados.largura => format!(
                    "A curva ficaria a {} mm do canto esquerdo e a largura da parede, {} mm, ainda não foi conferida. Meça a parede.",
                    numero(c),
                    numero(face.largura)
                ),
                LadoDoTrecho::Direita => format!(
                    "A curva ficaria a {} mm do canto esquerdo e a parede tem {} mm. Confira.",
                    numero(c),
                    numero(face.largura)
                ),
            };
            nota(texto, true)
        }
        _ => None,
    }
}

/// Um número em mm, como a tela o escreve.
fn numero(v: f64) -> String {
    ct::texto_do_valor(v, false)
}

/// O nome de um lado, como a tela mostra no botão.
pub fn nome_do_lado(lado: LadoDoTrecho) -> &'static str {
    match lado {
        LadoDoTrecho::Cima => "Cima",
        LadoDoTrecho::Baixo => "Baixo",
        LadoDoTrecho::Esquerda => "Esquerda",
        LadoDoTrecho::Direita => "Direita",
    }
}

/// O caminho escrito por extenso, como na ficha de medição: o último trecho vai até a borda; os outros
/// têm medida, ou "(medida?)" quando falta.
pub fn caminho_por_extenso(caminho: &[TrechoNaFace]) -> String {
    caminho
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if i + 1 == caminho.len() {
                return match t.lado {
                    LadoDoTrecho::Cima => "sobe até o teto",
                    LadoDoTrecho::Baixo => "desce até o piso",
                    LadoDoTrecho::Esquerda => "vai para a esquerda até o canto esquerdo",
                    LadoDoTrecho::Direita => "vai para a direita até o canto direito",
                }
                .to_owned();
            }
            let medida = match t.comprimento {
                Some(v) => ct::texto_do_valor(v, false),
                None => "(medida?)".to_owned(),
            };
            match t.lado {
                LadoDoTrecho::Cima => format!("sobe {medida}"),
                LadoDoTrecho::Baixo => format!("desce {medida}"),
                LadoDoTrecho::Esquerda => format!("vai {medida} para a esquerda"),
                LadoDoTrecho::Direita => format!("vai {medida} para a direita"),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A pergunta de quem desliga um caminho com curvas: `curvas` é o número de curvas dele.
pub fn pergunta_de_tirar(curvas: usize) -> String {
    if curvas == 1 {
        "Tirar o caminho com 1 curva?".to_owned()
    } else {
        format!("Tirar o caminho com {curvas} curvas?")
    }
}

/// O que a vista desenha de um caminho: a linha provável, o trecho que passa da parede e o texto.
#[derive(Clone, Debug, PartialEq)]
pub struct FaixaNaVista {
    pub ponto: Id<modelo::Ponto>,
    /// Vértices em px, do ponto em diante, dos trechos que ficam na parede. Menos de dois: vazia.
    pub linha: Vec<Ponto>,
    /// O trecho que passa da parede, em px (fora da linha).
    pub ambar: Option<(Ponto, Ponto)>,
    /// O texto no meio do trecho que passa ou que falta a medida.
    pub texto: Option<(Ponto, &'static str)>,
}

/// As faixas de cada caminho de cada ponto da face, em px. Sem altura ou fora da face, nenhuma.
pub fn faixas_na_vista(face: &Face, camera: Camera, tela: Tela) -> Vec<FaixaNaVista> {
    let px = |x: f64, y: f64| camera.para_tela(PontoPlanta::novo(x, y), tela);
    let mut saida = Vec::new();
    for ponto in &face.pontos {
        let FaixasDoPonto::Faixas(caminhos) = faixas_do_ponto(face, ponto) else {
            continue;
        };
        for trechos in caminhos {
            let mut linha: Vec<Ponto> = Vec::new();
            let mut ambar = None;
            let mut texto = None;
            for t in &trechos {
                let longo = comprimento(t) >= MENOR_TRECHO_MM;
                let (mx, my) = ((t.de.0 + t.ate.0) / 2.0, (t.de.1 + t.ate.1) / 2.0);
                match t.fim {
                    FimDoTrecho::Curva | FimDoTrecho::Borda => {
                        if longo {
                            acrescentar(&mut linha, &px, t);
                        }
                    }
                    FimDoTrecho::Falta => {
                        if longo {
                            acrescentar(&mut linha, &px, t);
                        }
                        texto = Some((px(mx, my), CURVA_SEM_MEDIDA));
                    }
                    FimDoTrecho::Passa => {
                        if longo {
                            ambar = Some((px(t.de.0, t.de.1), px(t.ate.0, t.ate.1)));
                        }
                        texto = Some((px(mx, my), PASSA_DA_PAREDE));
                    }
                }
            }
            if linha.len() < 2 {
                linha.clear();
            }
            if linha.is_empty() && ambar.is_none() && texto.is_none() {
                continue;
            }
            saida.push(FaixaNaVista {
                ponto: ponto.id,
                linha,
                ambar,
                texto,
            });
        }
    }
    saida
}

/// A legenda embaixo da folha: `None` sem ponto na face; com faixa desenhada, a de faixa; senão, a
/// frase "Sem faixa não quer dizer que está livre.". Não depende da câmera.
pub fn legenda(face: &Face) -> Option<&'static str> {
    if face.pontos.is_empty() {
        return None;
    }
    let camera = Camera {
        centro: PontoPlanta::novo(0.0, 0.0),
        px_por_mm: 1.0,
    };
    let tela = Tela {
        largura: 1.0,
        altura: 1.0,
    };
    let desenhada = faixas_na_vista(face, camera, tela)
        .iter()
        .any(|f| !f.linha.is_empty() || f.ambar.is_some());
    Some(if desenhada {
        LEGENDA_COM_FAIXA
    } else {
        LEGENDA_SEM_FAIXA
    })
}

/// Comprimento do trecho, em mm.
fn comprimento(t: &TrechoDaFaixa) -> f64 {
    (t.ate.0 - t.de.0).hypot(t.ate.1 - t.de.1)
}

/// Põe o vértice do fim do trecho na linha; se a linha está vazia, antes o de partida.
fn acrescentar(linha: &mut Vec<Ponto>, px: &impl Fn(f64, f64) -> Ponto, t: &TrechoDaFaixa) {
    if linha.is_empty() {
        linha.push(px(t.de.0, t.de.1));
    }
    linha.push(px(t.ate.0, t.ate.1));
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui::elevacao::{AlvoDaFace, PontoDaFace};
    use modelo::{Fase, Nivel, TipoDePonto};

    fn tr(lado: LadoDoTrecho, comprimento: Option<f64>) -> TrechoNaFace {
        TrechoNaFace { lado, comprimento }
    }

    fn cam() -> Camera {
        Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        }
    }

    fn tela() -> Tela {
        Tela {
            largura: 5000.0,
            altura: 3000.0,
        }
    }

    /// Um ponto de tomada a `distancia` do canto esquerdo, com `altura` e o caminho `cano`.
    fn ponto(distancia: f64, altura: Option<f64>, cano: Vec<Vec<TrechoNaFace>>) -> PontoDaFace {
        PontoDaFace {
            id: Id::novo(),
            parede: Id::novo(),
            tipo: TipoDePonto::TomadaBaixa,
            fase: Fase::Existente,
            distancia,
            altura,
            cano,
        }
    }

    /// Face de 4000 por 2700 com os pontos dados.
    fn face_com(pontos: Vec<PontoDaFace>) -> Face {
        face_de(4000.0, 2700.0, pontos)
    }

    /// Face de `largura` por `pe_direito` com os pontos dados.
    fn face_de(largura: f64, pe_direito: f64, pontos: Vec<PontoDaFace>) -> Face {
        Face {
            alvo: AlvoDaFace::Aresta {
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(largura, 0.0),
            },
            nivel: Id::<Nivel>::novo(),
            comodo: Some(Id::novo()),
            largura,
            pe_direito,
            paredes: Vec::new(),
            aberturas: Vec::new(),
            pontos,
        }
    }

    const FIRME: Estimados = Estimados {
        largura: false,
        pe_direito: false,
    };

    /// Ponto a 600 do canto esquerdo e 1100 do piso, com o caminho `cano`.
    fn no_meio(cano: Vec<Vec<TrechoNaFace>>) -> PontoDaFace {
        PontoDaFace {
            cano,
            ..ponto(600.0, Some(1100.0), Vec::new())
        }
    }

    /// As notas do ponto `no_meio` numa face de `largura` por `pe_direito`, só os textos e o alerta.
    fn textos_em(
        largura: f64,
        pe_direito: f64,
        cano: Vec<Vec<TrechoNaFace>>,
        estimados: Estimados,
    ) -> Vec<Vec<(String, bool)>> {
        let p = no_meio(cano);
        let face = face_de(largura, pe_direito, vec![p.clone()]);
        notas_das_curvas(&face, &p, estimados)
            .into_iter()
            .map(|caminho| caminho.into_iter().map(|n| (n.texto, n.alerta)).collect())
            .collect()
    }

    /// As notas numa face de 3520 por 2600, com as medidas firmes.
    fn textos(cano: Vec<Vec<TrechoNaFace>>) -> Vec<Vec<(String, bool)>> {
        textos_em(3520.0, 2600.0, cano, FIRME)
    }

    fn s(texto: &str, alerta: bool) -> (String, bool) {
        (texto.to_owned(), alerta)
    }

    /// O ponto na tela, pela mesma câmera que a vista usa.
    fn px(x: f64, y: f64) -> Ponto {
        cam().para_tela(PontoPlanta::novo(x, y), tela())
    }

    fn faixas(face: &Face) -> Vec<FaixaNaVista> {
        faixas_na_vista(face, cam(), tela())
    }

    #[test]
    fn caminho_por_extenso_do_exemplo_e_dos_casos_sem_medida() {
        assert_eq!(
            caminho_por_extenso(&[
                tr(LadoDoTrecho::Cima, Some(500.0)),
                tr(LadoDoTrecho::Direita, Some(800.0)),
                tr(LadoDoTrecho::Cima, None),
            ]),
            "sobe 500, vai 800 para a direita, sobe até o teto"
        );
        assert_eq!(
            caminho_por_extenso(&[
                tr(LadoDoTrecho::Esquerda, None),
                tr(LadoDoTrecho::Baixo, None),
            ]),
            "vai (medida?) para a esquerda, desce até o piso"
        );
        assert_eq!(
            caminho_por_extenso(&[
                tr(LadoDoTrecho::Cima, None),
                tr(LadoDoTrecho::Direita, None)
            ]),
            "sobe (medida?), vai para a direita até o canto direito"
        );
        assert_eq!(
            caminho_por_extenso(&[
                tr(LadoDoTrecho::Cima, Some(100.0)),
                tr(LadoDoTrecho::Esquerda, None)
            ]),
            "sobe 100, vai para a esquerda até o canto esquerdo"
        );
    }

    #[test]
    fn pergunta_de_tirar_no_singular_e_no_plural() {
        assert_eq!(pergunta_de_tirar(1), "Tirar o caminho com 1 curva?");
        assert_eq!(pergunta_de_tirar(2), "Tirar o caminho com 2 curvas?");
    }

    #[test]
    fn nomes_dos_lados_e_a_ordem_dos_botoes() {
        let nomes: Vec<&str> = LADOS.iter().map(|l| nome_do_lado(*l)).collect();
        assert_eq!(nomes, ["Cima", "Baixo", "Esquerda", "Direita"]);
    }

    #[test]
    fn faixa_do_exemplo_vira_linha_em_px() {
        let p = ponto(
            300.0,
            Some(1100.0),
            vec![vec![
                tr(LadoDoTrecho::Cima, Some(500.0)),
                tr(LadoDoTrecho::Direita, Some(800.0)),
                tr(LadoDoTrecho::Cima, None),
            ]],
        );
        let id = p.id;
        let f = faixas(&face_com(vec![p]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].ponto, id);
        assert_eq!(
            f[0].linha,
            vec![
                px(300.0, 1100.0),
                px(300.0, 1600.0),
                px(1100.0, 1600.0),
                px(1100.0, 2700.0)
            ]
        );
        assert_eq!(f[0].ambar, None);
        assert_eq!(f[0].texto, None);
    }

    #[test]
    fn trecho_que_passa_vai_em_ambar_fora_da_linha_com_texto() {
        // Curva em cima, depois a direita sai da parede: a linha para na curva, o âmbar vai de lá até a
        // borda, e o texto fica no meio do âmbar.
        let p = ponto(
            300.0,
            Some(1100.0),
            vec![vec![
                tr(LadoDoTrecho::Cima, Some(1600.0)),
                tr(LadoDoTrecho::Direita, Some(5000.0)),
                tr(LadoDoTrecho::Cima, None),
            ]],
        );
        let f = faixas(&face_com(vec![p]));
        assert_eq!(
            f[0].linha,
            vec![px(300.0, 1100.0), px(300.0, 2700.0)],
            "o trecho que passa não entra na linha"
        );
        assert_eq!(f[0].ambar, Some((px(300.0, 2700.0), px(4000.0, 2700.0))));
        assert_eq!(f[0].texto, Some((px(2150.0, 2700.0), PASSA_DA_PAREDE)));
    }

    #[test]
    fn trecho_que_falta_a_medida_e_linha_com_texto() {
        let p = ponto(
            300.0,
            Some(1100.0),
            vec![vec![
                tr(LadoDoTrecho::Cima, None),
                tr(LadoDoTrecho::Direita, None),
            ]],
        );
        let f = faixas(&face_com(vec![p]));
        assert_eq!(f[0].linha, vec![px(300.0, 1100.0), px(300.0, 2700.0)]);
        assert_eq!(f[0].ambar, None);
        assert_eq!(f[0].texto, Some((px(300.0, 1900.0), CURVA_SEM_MEDIDA)));
    }

    #[test]
    fn trecho_curto_nao_acrescenta_vertice_nem_ambar_mas_o_texto_fica() {
        // Ponto na borda da face, com a curva a 10 mm para fora: o trecho que passa não tem medida útil.
        let p = ponto(
            4000.0,
            Some(1100.0),
            vec![vec![
                tr(LadoDoTrecho::Direita, Some(10.0)),
                tr(LadoDoTrecho::Cima, None),
            ]],
        );
        let f = faixas(&face_com(vec![p]));
        assert_eq!(f.len(), 1, "o texto basta para o caminho entrar");
        assert!(f[0].linha.is_empty());
        assert_eq!(f[0].ambar, None);
        assert_eq!(f[0].texto, Some((px(4000.0, 1100.0), PASSA_DA_PAREDE)));
    }

    #[test]
    fn sem_altura_fora_da_face_e_trecho_de_zero_nao_entram() {
        let sem_altura = ponto(300.0, None, vec![vec![tr(LadoDoTrecho::Cima, None)]]);
        let fora = ponto(
            300.0,
            Some(3000.0),
            vec![vec![tr(LadoDoTrecho::Cima, None)]],
        );
        let no_teto = ponto(
            300.0,
            Some(2700.0),
            vec![vec![tr(LadoDoTrecho::Cima, None)]],
        );
        let f = faixas(&face_com(vec![sem_altura, fora]));
        assert!(f.is_empty(), "sem altura e fora não têm faixa");
        assert!(
            faixas(&face_com(vec![no_teto])).is_empty(),
            "o trecho de zero no teto não se desenha"
        );
    }

    #[test]
    fn legendas_as_tres() {
        assert_eq!(legenda(&face_com(Vec::new())), None);
        let sem = ponto(300.0, None, vec![vec![tr(LadoDoTrecho::Cima, None)]]);
        assert_eq!(legenda(&face_com(vec![sem])), Some(LEGENDA_SEM_FAIXA));
        let com = ponto(
            300.0,
            Some(1100.0),
            vec![vec![
                tr(LadoDoTrecho::Cima, Some(500.0)),
                tr(LadoDoTrecho::Cima, None),
            ]],
        );
        assert_eq!(legenda(&face_com(vec![com])), Some(LEGENDA_COM_FAIXA));
    }

    #[test]
    fn lados_da_curva_e_o_verbo_de_cada_lado() {
        assert_eq!(
            lados_da_curva(LadoDoTrecho::Cima),
            [LadoDoTrecho::Esquerda, LadoDoTrecho::Direita]
        );
        assert_eq!(
            lados_da_curva(LadoDoTrecho::Baixo),
            [LadoDoTrecho::Esquerda, LadoDoTrecho::Direita]
        );
        assert_eq!(
            lados_da_curva(LadoDoTrecho::Esquerda),
            [LadoDoTrecho::Cima, LadoDoTrecho::Baixo]
        );
        assert_eq!(
            lados_da_curva(LadoDoTrecho::Direita),
            [LadoDoTrecho::Cima, LadoDoTrecho::Baixo]
        );
        assert_eq!(verbo_do_trecho(LadoDoTrecho::Cima), "Sobe");
        assert_eq!(verbo_do_trecho(LadoDoTrecho::Baixo), "Desce");
        assert_eq!(
            verbo_do_trecho(LadoDoTrecho::Esquerda),
            "Vai para a esquerda"
        );
        assert_eq!(verbo_do_trecho(LadoDoTrecho::Direita), "Vai para a direita");
    }

    #[test]
    fn uma_nota_de_cada_tipo_com_as_frases_exatas() {
        // Ponto a 600 do canto e 1100 do piso, numa face de 3520 por 2600.
        let cano = vec![
            // Curva em pé a 1600 do piso: dentro da face.
            vec![
                tr(LadoDoTrecho::Cima, Some(500.0)),
                tr(LadoDoTrecho::Direita, None),
            ],
            // Falta a medida da curva.
            vec![
                tr(LadoDoTrecho::Cima, None),
                tr(LadoDoTrecho::Direita, None),
            ],
            // Curva em cima a 3100: passa do teto de 2600.
            vec![
                tr(LadoDoTrecho::Cima, Some(2000.0)),
                tr(LadoDoTrecho::Direita, None),
            ],
            // Curva embaixo do piso, a -200.
            vec![
                tr(LadoDoTrecho::Baixo, Some(1300.0)),
                tr(LadoDoTrecho::Direita, None),
            ],
            // Curva à esquerda do canto, a -200.
            vec![
                tr(LadoDoTrecho::Esquerda, Some(800.0)),
                tr(LadoDoTrecho::Cima, None),
            ],
            // Curva à direita a 3720: passa da parede de 3520.
            vec![
                tr(LadoDoTrecho::Direita, Some(3120.0)),
                tr(LadoDoTrecho::Cima, None),
            ],
            // Curva deitada dentro da face, a 1000 do canto.
            vec![
                tr(LadoDoTrecho::Direita, Some(400.0)),
                tr(LadoDoTrecho::Cima, None),
            ],
        ];
        assert_eq!(
            textos(cano),
            vec![
                vec![s("curva a 1600 mm do piso", false)],
                vec![s(CURVA_SEM_MEDIDA, false)],
                vec![s(
                    "A curva ficaria a 3100 mm do piso e a parede tem 2600 mm de altura. Confira.",
                    true
                )],
                vec![s("A curva ficaria 200 mm abaixo do piso. Confira.", true)],
                vec![s(
                    "A curva ficaria 200 mm além do canto esquerdo. Confira.",
                    true
                )],
                vec![s(
                    "A curva ficaria a 3720 mm do canto esquerdo e a parede tem 3520 mm. Confira.",
                    true
                )],
                vec![s("curva a 1000 mm do canto esquerdo", false)],
            ]
        );
    }

    #[test]
    fn medida_estimada_troca_a_frase_so_na_direcao_estimada() {
        // Teto estimado: 1100 + 1700 = 2800, com o pé-direito de 2700 estimado.
        let cima = vec![vec![
            tr(LadoDoTrecho::Cima, Some(1700.0)),
            tr(LadoDoTrecho::Direita, None),
        ]];
        let so_teto = Estimados {
            largura: false,
            pe_direito: true,
        };
        assert_eq!(
            textos_em(4000.0, 2700.0, cima.clone(), so_teto),
            vec![vec![s(
                "A curva ficaria a 2800 mm do piso e a altura da parede, 2700 mm, ainda não foi conferida. Meça a altura.",
                true
            )]]
        );
        // A largura é firme: o teto estimado não muda a frase da largura.
        let direita = vec![vec![
            tr(LadoDoTrecho::Direita, Some(3600.0)),
            tr(LadoDoTrecho::Cima, None),
        ]];
        assert_eq!(
            textos_em(4000.0, 2700.0, direita.clone(), so_teto),
            vec![vec![s(
                "A curva ficaria a 4200 mm do canto esquerdo e a parede tem 4000 mm. Confira.",
                true
            )]]
        );
        // Largura estimada: a frase da direita diz que a medida ainda não foi conferida.
        let so_largura = Estimados {
            largura: true,
            pe_direito: false,
        };
        assert_eq!(
            textos_em(4000.0, 2700.0, direita, so_largura),
            vec![vec![s(
                "A curva ficaria a 4200 mm do canto esquerdo e a largura da parede, 4000 mm, ainda não foi conferida. Meça a parede.",
                true
            )]]
        );
        // E o teto firme ignora a largura estimada.
        assert_eq!(
            textos_em(4000.0, 2700.0, cima, so_largura),
            vec![vec![s(
                "A curva ficaria a 2800 mm do piso e a parede tem 2700 mm de altura. Confira.",
                true
            )]]
        );
    }

    #[test]
    fn curva_exatamente_na_borda_nao_e_alerta() {
        // 1100 + 1500 = 2600: a curva cai na borda do teto, sem alerta.
        let cano = vec![vec![
            tr(LadoDoTrecho::Cima, Some(1500.0)),
            tr(LadoDoTrecho::Direita, None),
        ]];
        assert_eq!(
            textos(cano),
            vec![vec![s("curva a 2600 mm do piso", false)]]
        );
    }

    #[test]
    fn sem_altura_ou_fora_da_face_da_listas_vazias() {
        let cano = vec![
            vec![tr(LadoDoTrecho::Cima, None)],
            vec![tr(LadoDoTrecho::Baixo, None)],
        ];
        let sem = PontoDaFace {
            cano: cano.clone(),
            ..ponto(600.0, None, Vec::new())
        };
        let face = face_de(3520.0, 2600.0, vec![sem.clone()]);
        assert_eq!(
            notas_das_curvas(&face, &sem, FIRME),
            vec![Vec::<NotaDaCurva>::new(), Vec::new()]
        );
        // Altura 2700 passa do teto de 2600: fora da face.
        let fora = PontoDaFace {
            cano,
            ..ponto(600.0, Some(2700.0), Vec::new())
        };
        let face = face_de(3520.0, 2600.0, vec![fora.clone()]);
        assert_eq!(
            notas_das_curvas(&face, &fora, FIRME),
            vec![Vec::<NotaDaCurva>::new(), Vec::new()]
        );
    }

    #[test]
    fn duas_curvas_no_mesmo_caminho_dao_duas_notas_na_ordem() {
        // Ponto a 300 do canto e 1100 do piso, numa face de 4000 por 2700.
        // Sobe 500 (curva a 1600 do piso), vai 800 para a direita (curva a 1100 do canto), sobe até o teto.
        let cano = vec![vec![
            tr(LadoDoTrecho::Cima, Some(500.0)),
            tr(LadoDoTrecho::Direita, Some(800.0)),
            tr(LadoDoTrecho::Cima, None),
        ]];
        let p = PontoDaFace {
            cano,
            ..ponto(300.0, Some(1100.0), Vec::new())
        };
        let face = face_com(vec![p.clone()]);
        let notas = notas_das_curvas(&face, &p, FIRME);
        assert_eq!(
            notas
                .into_iter()
                .map(|caminho| caminho
                    .into_iter()
                    .map(|n| (n.texto, n.alerta))
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            vec![vec![
                s("curva a 1600 mm do piso", false),
                s("curva a 1100 mm do canto esquerdo", false),
            ]]
        );
    }
}
