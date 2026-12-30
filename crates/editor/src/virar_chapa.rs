//! Virar chapa (etapa 3A, V1b): a sugestão de conversão de um modelo livre do projeto em chapas. Monta a lista de
//! linhas da janela "Virar chapa": nome, medidas, material, veio, posição, e se a linha está marcada ou travada (com o
//! motivo). Nada aqui grava: o projeto só muda depois, com a confirmação.
//!
//! Medidas em `Medida` (micrômetros). A posição da chapa vai no sistema do objeto, em milímetros, como `Transformacao`.

use std::fmt;

use catalogo::CatalogoDaEmpresa;
use modelo::{
    CODIGO_A_DEFINIR_DESENHO, GeometriaLivre, Id, Material, Medida, ObjetoLivre, OrigemUsinagem,
    Ponto2, Projeto, TipoMaterial, Transformacao, Tx, Usinagem, Veio, contorno_simples,
    material_do_projeto_pelo_nome,
};
use modelo_livre::placa::{MotivoDeFicar, PecaDoDesenho, PlacaPlana};

use crate::chapa_livre::OrigemDaOpcao;
use crate::importacao::{
    COMPRIMENTO_DA_CHAPA_PROVISORIA_MM, LARGURA_DA_CHAPA_PROVISORIA_MM, LimitesDeEspessura,
};
use crate::materiais_do_acervo::copia_existente;

/// Folga (mm) entre a espessura desenhada e a do material para o material servir: 0,05 mm.
pub(crate) const FOLGA_DA_ESPESSURA_MM: f64 = 0.05;

/// O material que a chapa vai usar.
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialDaLinha {
    /// Uma chapa do projeto, de espessura que bate.
    DoProjeto(Id<Material>),
    /// Uma chapa do catálogo da empresa que o projeto ainda não tem: a cópia entra no projeto só ao virar a chapa.
    DoCatalogo { codigo: String, nome: String },
    /// Um material provisório, a trocar depois; `origem` é o material pintado, se há (dá a cor, a foto e o veio).
    Provisorio {
        nome: String,
        origem: Option<Id<Material>>,
    },
}

/// Uma linha da janela: uma peça do desenho.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeConversao {
    pub faces: Vec<u32>,
    pub instancia: Option<u32>,
    pub nome: String,
    /// O que a chapa seria; `None` se a peça não serve.
    pub chapa: Option<ChapaSugerida>,
    /// Vai virar chapa. Peça que não serve nunca fica marcada.
    pub marcada: bool,
    /// Por que não serve.
    pub motivo: Option<String>,
    /// A versão da peça com arco: `Some(true)` é a arredondada (como nasce); `Some(false)` é a facetada, com lados
    /// retos. `None` se não há chapa ou se a peça não tem arco.
    pub arredondar: Option<bool>,
    /// A versão facetada (com a arredondada dentro, em `arredondada`), para trocar a versão em uso. `None` sem arco.
    placa_original: Option<PlacaPlana>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChapaSugerida {
    pub comprimento: Medida,
    pub largura: Medida,
    /// A espessura gravada: a do material, se ele serve; senão a desenhada.
    pub espessura: Medida,
    pub material: MaterialDaLinha,
    pub veio: Veio,
    /// Posição da chapa no sistema do objeto do desenho livre.
    pub posicao: Transformacao,
    /// Os recortes da peça (sobras e furos), um `Usinagem::Recorte` por item de `placa.recortes_um`, na ordem, em
    /// `Medida` (µm), no plano da chapa. Vazio na peça retangular. Trocar material ou girar o veio não muda.
    pub usinagens: Vec<Usinagem>,
    pub pinturas_diferentes: bool,
    pub perde_pintura: bool,
    /// A linha é provisória, ou o material do projeto está "a definir": a chapa ainda não tem o material de vez.
    pub a_definir: bool,
    /// A peça tem curva que não é arco de círculo, ou a versão arredondada não coube: a janela avisa. Copiado da
    /// placa em uso.
    pub curva_em_lados_retos: bool,
    /// A medida exata da versão em uso, para refazer a conta ao trocar o material.
    placa: PlacaPlana,
    /// O veio foi girado pela pessoa.
    veio_girado: bool,
}

/// A janela inteira.
#[derive(Clone, Debug)]
pub struct Conversao {
    objeto: Id<ObjetoLivre>,
    geometria: GeometriaLivre,
    linhas: Vec<LinhaDeConversao>,
    /// Sobra no desenho mesmo com todas as peças que servem marcadas (face, aresta ou instância que não é de nenhuma
    /// peça convertida, ou peça de fora da escolha). Conta uma vez, no preparo, pelo mesmo caminho da gravação.
    sobra_solta: bool,
}

/// Para onde vai a peça virada em chapa: um móvel novo, ou um móvel livre do mesmo ambiente que já existe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DestinoDaConversao {
    MovelNovo,
    Movel(Id<modelo::Movel>),
}

/// O que a conversão gravou: o móvel (novo ou o escolhido), as chapas na ordem das linhas marcadas, e se o objeto do
/// desenho saiu do projeto (ficou sem peça).
#[derive(Clone, Debug, PartialEq)]
pub struct ResultadoDaConversao {
    pub movel: Id<modelo::Movel>,
    pub chapas: Vec<Id<modelo::Chapa>>,
    pub desenho_acabou: bool,
    /// Avisos do acervo ao trazer as cópias do catálogo (vazio quando não há).
    pub avisos: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroVirarChapa {
    SomenteLeitura,
    Inexistente,
    NaoAbre,
    NadaEscolhido,
    NadaMarcado,
    Mudou,
    DestinoNaoServe,
    /// A frase que o núcleo deu, com " Nada foi alterado." no fim.
    Recusado(String),
}

impl fmt::Display for ErroVirarChapa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texto = match self {
            Self::SomenteLeitura => "o projeto está aberto só para leitura",
            Self::Inexistente => "o modelo livre não está no projeto",
            Self::NaoAbre => "o modelo livre não abre",
            Self::NadaEscolhido => {
                "Não há peça para virar chapa. Escolha uma face da peça, ou o desenho inteiro."
            }
            Self::NadaMarcado => "Marque ao menos uma peça.",
            Self::Mudou => {
                "O desenho ou o catálogo mudou desde a conferência. Abra a janela de novo. Nada foi alterado."
            }
            Self::DestinoNaoServe => {
                "O móvel escolhido não recebe estas peças. Escolha outro. Nada foi alterado."
            }
            Self::Recusado(frase) => frase.as_str(),
        };
        f.write_str(texto)
    }
}

impl Conversao {
    /// A conversão de `objeto`, com as linhas já contadas (ver `Sessao::preparar_virar_chapa`).
    pub(crate) fn nova(
        objeto: Id<ObjetoLivre>,
        geometria: GeometriaLivre,
        linhas: Vec<LinhaDeConversao>,
        sobra_solta: bool,
    ) -> Self {
        Conversao {
            objeto,
            geometria,
            linhas,
            sobra_solta,
        }
    }

    /// Se o desenho fica com algo depois da conversão: uma linha não marcada (ela continua no desenho), ou sobra solta
    /// que nenhuma marcação tira. `false` é o caso em que o objeto sai do projeto.
    pub fn sobra_no_desenho(&self) -> bool {
        self.sobra_solta || self.que_ficam() > 0
    }

    pub fn objeto(&self) -> Id<ObjetoLivre> {
        self.objeto
    }

    pub fn linhas(&self) -> &[LinhaDeConversao] {
        &self.linhas
    }

    /// A geometria do objeto de onde a conversão saiu.
    pub(crate) fn geometria(&self) -> &GeometriaLivre {
        &self.geometria
    }

    /// Quantas linhas estão marcadas.
    pub fn marcadas(&self) -> usize {
        self.linhas.iter().filter(|l| l.marcada).count()
    }

    /// Quantas linhas não estão marcadas.
    pub fn que_ficam(&self) -> usize {
        self.linhas.iter().filter(|l| !l.marcada).count()
    }

    /// Quantas linhas marcadas perdem a pintura da peça.
    pub fn perdem_pintura(&self) -> usize {
        self.linhas
            .iter()
            .filter(|l| l.marcada && l.chapa.as_ref().is_some_and(|c| c.perde_pintura))
            .count()
    }

    /// Quantas linhas marcadas estão com o material "a definir" (provisórias, ou do projeto marcado assim).
    pub fn provisorias(&self) -> usize {
        self.linhas
            .iter()
            .filter(|l| l.marcada && l.chapa.as_ref().is_some_and(|c| c.a_definir))
            .count()
    }

    /// Marca ou desmarca a linha `i`. Devolve se mudou. Peça que não serve, ou índice inválido: `false`.
    pub fn marcar(&mut self, i: usize, marcada: bool) -> bool {
        let Some(linha) = self.linhas.get_mut(i) else {
            return false;
        };
        if linha.chapa.is_none() || linha.marcada == marcada {
            return false;
        }
        linha.marcada = marcada;
        true
    }

    /// Marca ou desmarca todas as linhas que servem; as que não servem continuam desmarcadas.
    pub fn marcar_todas(&mut self, marcada: bool) {
        for linha in self.linhas.iter_mut().filter(|l| l.chapa.is_some()) {
            linha.marcada = marcada;
        }
    }

    /// Gira o veio da linha `i`: só se o veio não é `Indiferente`. Devolve se girou.
    pub fn girar_veio(&mut self, i: usize) -> bool {
        let Some(chapa) = self.linhas.get_mut(i).and_then(|l| l.chapa.as_mut()) else {
            return false;
        };
        let veio = match chapa.veio {
            Veio::Comprimento => Veio::Largura,
            Veio::Largura => Veio::Comprimento,
            Veio::Indiferente => return false,
        };
        chapa.veio = veio;
        chapa.veio_girado = !chapa.veio_girado;
        true
    }

    /// Troca a versão da peça da linha `i`: `true` é a arredondada (arco de círculo), `false` a facetada (lados retos).
    /// Refaz comprimento, largura, posição, recortes e `curva_em_lados_retos`; material, espessura, veio, giro,
    /// `a_definir`, marcação e pinturas não mudam. Devolve se mudou. Índice inválido, linha sem arco, ou o valor que já
    /// está na linha: `false`, e nada muda.
    pub fn arredondar(&mut self, i: usize, arredondar: bool) -> bool {
        let Some(linha) = self.linhas.get_mut(i) else {
            return false;
        };
        if linha.arredondar.is_none() || linha.arredondar == Some(arredondar) {
            return false;
        }
        let Some(original) = linha.placa_original.as_ref() else {
            return false;
        };
        let nova = if arredondar {
            match original.arredondada.as_deref() {
                Some(arredondada) => arredondada.clone(),
                None => return false,
            }
        } else {
            original.clone()
        };
        let Some(chapa) = linha.chapa.as_mut() else {
            return false;
        };
        let Ok((comprimento, largura, posicao, usinagens)) =
            geometria_da_placa(&nova, chapa.espessura)
        else {
            return false;
        };
        chapa.comprimento = comprimento;
        chapa.largura = largura;
        chapa.posicao = posicao;
        chapa.usinagens = usinagens;
        chapa.curva_em_lados_retos = nova.curva_em_lados_retos;
        chapa.placa = nova;
        linha.arredondar = Some(arredondar);
        true
    }

    /// Os materiais que servem à linha `i`: os do projeto e, com `catalogo`, as chapas do catálogo que o projeto ainda
    /// não tem. Serve pela mesma regra de `serve_na_escolha`. Por nome sem diferença de maiúscula; empate pela origem
    /// (o projeto antes do catálogo). Linha sem chapa ou índice inválido: vazio.
    pub fn materiais_que_servem(
        &self,
        projeto: &Projeto,
        catalogo: Option<&CatalogoDaEmpresa>,
        i: usize,
    ) -> Vec<(OrigemDaOpcao, String)> {
        let Some(placa) = self
            .linhas
            .get(i)
            .and_then(|l| l.chapa.as_ref())
            .map(|c| &c.placa)
        else {
            return Vec::new();
        };
        let mut saida: Vec<(OrigemDaOpcao, String)> = projeto
            .materiais()
            .iter()
            .filter(|(_, mat)| serve_na_escolha(placa, mat))
            .map(|(id, mat)| (OrigemDaOpcao::Projeto(id), mat.nome.clone()))
            .collect();
        if let Some(catalogo) = catalogo {
            saida.extend(
                catalogo
                    .chapas()
                    .filter(|mat| {
                        serve_na_escolha(placa, mat)
                            && copia_existente(projeto.materiais(), mat).is_none()
                    })
                    .map(|mat| {
                        (
                            OrigemDaOpcao::Catalogo(mat.codigo.clone()),
                            mat.nome.clone(),
                        )
                    }),
            );
        }
        saida.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then(a.0.cmp(&b.0))
        });
        saida
    }

    /// Troca o material da linha `i`. `None` volta à sugestão. `Some(origem)` que serve refaz a chapa com ele, e o giro
    /// do veio zera. Do catálogo, a cópia que o projeto já tem vira `DoProjeto`; senão a linha guarda o código
    /// (`DoCatalogo`) e a cópia entra no projeto só ao virar. Material que não serve, catálogo ausente ou sem o código,
    /// linha sem chapa ou índice inválido: `false`, e nada muda.
    pub fn trocar_material(
        &mut self,
        projeto: &Projeto,
        catalogo: Option<&CatalogoDaEmpresa>,
        i: usize,
        origem: Option<&OrigemDaOpcao>,
    ) -> bool {
        let Some(antiga) = self.linhas.get(i).and_then(|l| l.chapa.clone()) else {
            return false;
        };
        let placa = antiga.placa.clone();
        let nova = match origem {
            None => match chapa_da_placa(projeto, &placa) {
                Ok(chapa) => chapa,
                Err(_) => return false,
            },
            Some(OrigemDaOpcao::Projeto(id)) => {
                let Some(mat) = projeto.obter(*id) else {
                    return false;
                };
                match chapa_com_material(&placa, antiga, mat, MaterialDaLinha::DoProjeto(*id)) {
                    Some(chapa) => chapa,
                    None => return false,
                }
            }
            Some(OrigemDaOpcao::Catalogo(codigo)) => {
                let Some(mat) = catalogo.and_then(|c| c.material(codigo)) else {
                    return false;
                };
                let material = match copia_existente(projeto.materiais(), mat) {
                    Some(id) => MaterialDaLinha::DoProjeto(id),
                    None => MaterialDaLinha::DoCatalogo {
                        codigo: codigo.clone(),
                        nome: mat.nome.clone(),
                    },
                };
                match chapa_com_material(&placa, antiga, mat, material) {
                    Some(chapa) => chapa,
                    None => return false,
                }
            }
        };
        match self.linhas.get_mut(i) {
            Some(linha) => {
                linha.chapa = Some(nova);
                true
            }
            None => false,
        }
    }
}

/// O texto de uma medida para as frases: milímetros com vírgula, até 3 casas, sem zeros à direita (`18000` µm vira
/// "18"; `18060` vira "18,06"; `2900` vira "2,9").
pub fn texto_da_medida(m: Medida) -> String {
    let um = m.um();
    let sinal = if um < 0 { "-" } else { "" };
    let absoluto = um.unsigned_abs();
    let inteiro = absoluto / 1000;
    let decimal = absoluto % 1000;
    if decimal == 0 {
        return format!("{sinal}{inteiro}");
    }
    let casas = format!("{decimal:03}");
    format!("{sinal}{inteiro},{}", casas.trim_end_matches('0'))
}

/// O material do projeto cujo nome na face é `nome` (`mat-projeto:<id>`). Nome de fora ou material que não está no
/// projeto: `None`.
fn material_pintado<'a>(projeto: &'a Projeto, nome: &str) -> Option<(Id<Material>, &'a Material)> {
    let id = material_do_projeto_pelo_nome(nome)?;
    projeto.obter(id).map(|mat| (id, mat))
}

/// O veio da chapa: `Comprimento` ou `Largura` pelo sentido da pintura, trocados se a pessoa girou.
fn sentido_do_veio(no_comprimento: bool, girado: bool) -> Veio {
    if no_comprimento != girado {
        Veio::Comprimento
    } else {
        Veio::Largura
    }
}

/// As medidas da placa em `Medida` (espessura, comprimento, largura). `None` se alguma não cabe.
fn medidas_da_placa(placa: &PlacaPlana) -> Option<(Medida, Medida, Medida)> {
    Some((
        Medida::de_mm(placa.espessura_mm)?,
        Medida::de_mm(placa.comprimento_mm)?,
        Medida::de_mm(placa.largura_mm)?,
    ))
}

/// Se o material `mat` serve à placa na escolha: chapa do projeto, que não é "a definir", com a espessura que bate pela
/// folga de 0,05 mm.
fn serve_na_escolha(placa: &PlacaPlana, mat: &Material) -> bool {
    !mat.a_definir()
        && mat.e_chapa()
        && mat
            .espessura()
            .is_some_and(|e| (placa.espessura_mm - e.mm()).abs() <= FOLGA_DA_ESPESSURA_MM + 1e-9)
}

/// A chapa da linha `antiga` com o material `mat` (do projeto ou do catálogo), com a origem `material`: a espessura do
/// material, o veio pela pintura e a posição. `None` se o material não serve à placa ou a posição não cabe.
fn chapa_com_material(
    placa: &PlacaPlana,
    antiga: ChapaSugerida,
    mat: &Material,
    material: MaterialDaLinha,
) -> Option<ChapaSugerida> {
    if !serve_na_escolha(placa, mat) {
        return None;
    }
    let espessura = mat.espessura()?;
    // O veio segue o sentido da pintura, se havia; senão, corre no comprimento.
    let veio = if matches!(mat.tipo, TipoMaterial::Chapa { tem_veio: true, .. }) {
        sentido_do_veio(
            placa.pintura.as_ref().is_none_or(|p| p.veio_no_comprimento),
            false,
        )
    } else {
        Veio::Indiferente
    };
    let posicao = posicao_da_placa(placa, espessura).ok()?;
    Some(ChapaSugerida {
        material,
        espessura,
        veio,
        posicao,
        // A escolha não aceita material "a definir": a chapa nunca fica com ele.
        a_definir: false,
        veio_girado: false,
        ..antiga
    })
}

/// Se a cópia do catálogo `mat` ainda serve à linha `chapa` na hora de virar: serve à placa, tem a espessura que a
/// linha guardou, tem (ou não) veio como a linha guardou e tem o nome que a linha guardou. Senão, o catálogo mudou
/// desde a conferência.
pub(crate) fn catalogo_ainda_serve(chapa: &ChapaSugerida, mat: &Material) -> bool {
    let nome_guardado = match &chapa.material {
        MaterialDaLinha::DoCatalogo { nome, .. } => nome == &mat.nome,
        _ => false,
    };
    nome_guardado
        && serve_na_escolha(&chapa.placa, mat)
        && mat.espessura() == Some(chapa.espessura)
        && matches!(mat.tipo, TipoMaterial::Chapa { tem_veio: true, .. })
            == (chapa.veio != Veio::Indiferente)
}

/// A conta de uma linha: a chapa sugerida, ou o motivo de a peça não servir. Os `limites` são os da empresa.
pub(crate) fn conta_da_linha(
    projeto: &Projeto,
    placa: &PlacaPlana,
    limites: LimitesDeEspessura,
) -> Result<ChapaSugerida, String> {
    let Some((_, comprimento, largura)) = medidas_da_placa(placa) else {
        return Err("é grande demais".to_string());
    };
    if comprimento.um() <= 0 || largura.um() <= 0 {
        return Err("é pequena demais".to_string());
    }
    // Os limites valem para a espessura que será gravada: a do material, se ele bate; senão a desenhada.
    let chapa = chapa_da_placa(projeto, placa)?;
    let gravada = chapa.espessura;
    if gravada < limites.minima || gravada > limites.maxima {
        return Err(format!(
            "tem {} mm de espessura; chapa vai de {} a {} mm",
            texto_da_medida(gravada),
            texto_da_medida(limites.minima),
            texto_da_medida(limites.maxima)
        ));
    }
    Ok(chapa)
}

/// A chapa sugerida para a placa: o material (do projeto, se a pintura bate; senão provisório), o veio e a posição.
/// Não checa os limites da empresa (`conta_da_linha` checa depois).
fn chapa_da_placa(projeto: &Projeto, placa: &PlacaPlana) -> Result<ChapaSugerida, String> {
    let Some((espessura, _, _)) = medidas_da_placa(placa) else {
        return Err("é grande demais".to_string());
    };
    let pintado = placa
        .pintura
        .as_ref()
        .and_then(|p| material_pintado(projeto, &p.material));
    let (material, espessura_gravada) = match pintado {
        Some((id, mat)) => match mat.espessura() {
            Some(esp_material)
                if mat.e_chapa()
                    && (placa.espessura_mm - esp_material.mm()).abs()
                        <= FOLGA_DA_ESPESSURA_MM + 1e-9 =>
            {
                (MaterialDaLinha::DoProjeto(id), esp_material)
            }
            _ => (
                MaterialDaLinha::Provisorio {
                    nome: format!(
                        "Desenho · {} · {} mm (a definir)",
                        mat.nome,
                        texto_da_medida(espessura)
                    ),
                    origem: Some(id),
                },
                espessura,
            ),
        },
        None => (
            MaterialDaLinha::Provisorio {
                nome: format!(
                    "Desenho · Sem material · {} mm (a definir)",
                    texto_da_medida(espessura)
                ),
                origem: None,
            },
            espessura,
        ),
    };

    let veio = match (pintado, placa.pintura.as_ref()) {
        (Some((_, mat)), Some(pintura))
            if matches!(mat.tipo, TipoMaterial::Chapa { tem_veio: true, .. }) =>
        {
            sentido_do_veio(pintura.veio_no_comprimento, false)
        }
        _ => Veio::Indiferente,
    };

    let a_definir = match &material {
        MaterialDaLinha::Provisorio { .. } => true,
        MaterialDaLinha::DoCatalogo { .. } => false,
        MaterialDaLinha::DoProjeto(id) => projeto.obter(*id).is_some_and(|mat| mat.a_definir()),
    };
    // Pintura que some (material apagado do projeto) é perdida: a janela avisa.
    let perde_pintura = placa.perde_pintura || (placa.pintura.is_some() && pintado.is_none());
    let (comprimento, largura, posicao, usinagens) = geometria_da_placa(placa, espessura_gravada)?;
    Ok(ChapaSugerida {
        comprimento,
        largura,
        espessura: espessura_gravada,
        material,
        veio,
        posicao,
        usinagens,
        pinturas_diferentes: placa.pinturas_diferentes,
        perde_pintura,
        a_definir,
        curva_em_lados_retos: placa.curva_em_lados_retos,
        placa: placa.clone(),
        veio_girado: false,
    })
}

/// O comprimento, a largura, a posição e os recortes da chapa da placa, com a espessura gravada `espessura`. Usado
/// ao virar a peça e ao trocar a versão (arredondada ou facetada): a mesma conta nos dois casos.
fn geometria_da_placa(
    placa: &PlacaPlana,
    espessura: Medida,
) -> Result<(Medida, Medida, Transformacao, Vec<Usinagem>), String> {
    let Some((_, comprimento, largura)) = medidas_da_placa(placa) else {
        return Err("é grande demais".to_string());
    };
    let posicao = posicao_da_placa(placa, espessura)?;
    let usinagens = usinagens_dos_recortes(&placa.recortes_um)?;
    Ok((comprimento, largura, posicao, usinagens))
}

/// Os recortes da placa como `Usinagem::Recorte`, na ordem. Recorte com coordenada que não cabe em `Medida` ou que não
/// passa em `contorno_simples`: `Err` com a frase da peça travada.
fn usinagens_dos_recortes(recortes: &[Vec<[i64; 2]>]) -> Result<Vec<Usinagem>, String> {
    recortes
        .iter()
        .map(|recorte| {
            let pontos: Option<Vec<Ponto2>> = recorte
                .iter()
                .map(|[x, y]| {
                    let x = i32::try_from(*x).ok()?;
                    let y = i32::try_from(*y).ok()?;
                    Some(Ponto2::novo(Medida::de_um(x), Medida::de_um(y)))
                })
                .collect();
            let contorno = pontos
                .filter(|_| contorno_simples(recorte))
                .ok_or_else(|| MotivoDeFicar::Recortada.to_string())?;
            Ok(Usinagem::Recorte {
                contorno,
                origem: OrigemUsinagem::Manual,
                fita: None,
            })
        })
        .collect()
}

/// A posição da chapa: a face principal fica no lugar, e a diferença de espessura vai para o verso. Os eixos são o
/// comprimento, a largura e a normal, como em `posicao_da_chapa` do importador.
fn posicao_da_placa(placa: &PlacaPlana, espessura: Medida) -> Result<Transformacao, String> {
    let normal = placa.normal;
    let origem = placa.canto_mm - normal * espessura.mm();
    let posicao = Transformacao {
        translacao: origem.to_array(),
        rotacao: [
            [placa.eixo_comprimento.x, placa.eixo_largura.x, normal.x],
            [placa.eixo_comprimento.y, placa.eixo_largura.y, normal.y],
            [placa.eixo_comprimento.z, placa.eixo_largura.z, normal.z],
        ],
    };
    if !posicao.e_finita() || !posicao.e_rotacao() {
        return Err("está numa posição que a chapa não aceita".to_string());
    }
    Ok(posicao)
}

/// O nome da linha: o do grupo da peça (ou o da instância), sem espaços nas pontas. Vazio ou "Peça" vira "Peça N",
/// com N a posição da linha (1 é a primeira).
fn nome_da_linha(nome: &str, posicao: usize) -> String {
    let limpo = nome.trim();
    if limpo.is_empty() || limpo == "Peça" {
        format!("Peça {}", posicao + 1)
    } else {
        limpo.to_string()
    }
}

/// A linha de uma peça do desenho, na posição `posicao` da lista (0 é a primeira). Peça que não serve fica desmarcada,
/// com o motivo, e sem chapa.
pub(crate) fn linha_da_peca(
    projeto: &Projeto,
    peca: &PecaDoDesenho,
    limites: LimitesDeEspessura,
    posicao: usize,
) -> LinhaDeConversao {
    // A chapa nasce da versão arredondada, se a peça tem arco; a facetada fica guardada para trocar.
    let (chapa, motivo) = match &peca.medida {
        Err(motivo) => (None, Some(motivo.to_string())),
        Ok(placa) => match conta_da_linha(
            projeto,
            placa.arredondada.as_deref().unwrap_or(placa),
            limites,
        ) {
            Ok(chapa) => (Some(chapa), None),
            Err(motivo) => (None, Some(motivo)),
        },
    };
    let placa_original = peca
        .medida
        .as_ref()
        .ok()
        .filter(|p| p.arredondada.is_some())
        .cloned();
    let arredondar = if chapa.is_some() && placa_original.is_some() {
        Some(true)
    } else {
        None
    };
    LinhaDeConversao {
        faces: peca.faces.clone(),
        instancia: peca.instancia,
        nome: nome_da_linha(&peca.nome, posicao),
        chapa,
        marcada: motivo.is_none(),
        motivo,
        arredondar,
        placa_original,
    }
}

/// Um material provisório que a conversão pede: a linha provisória (`nome`), o material de origem (dá cor, textura e
/// aparência) e o veio.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PedidoDeMaterial {
    pub nome: String,
    pub origem: Option<Id<Material>>,
    pub espessura: Medida,
    pub tem_veio: bool,
}

/// Os materiais provisórios do desenho, um por (nome, origem, espessura, veio), na ordem dos pedidos. Reusa um material
/// do projeto que já é provisório do mesmo jeito; senão cria um. Dentro da transação `tx`.
pub(crate) fn materiais_do_desenho(
    tx: &mut Tx<'_>,
    pedidos: &[PedidoDeMaterial],
) -> Vec<Id<Material>> {
    let mut grupos: Vec<&PedidoDeMaterial> = Vec::new();
    let mut do_pedido: Vec<usize> = Vec::with_capacity(pedidos.len());
    for p in pedidos {
        let i = match grupos.iter().position(|g| *g == p) {
            Some(i) => i,
            None => {
                grupos.push(p);
                grupos.len() - 1
            }
        };
        do_pedido.push(i);
    }
    let ids: Vec<Id<Material>> = grupos.iter().map(|g| material_provisorio(tx, g)).collect();
    do_pedido.into_iter().map(|i| ids[i]).collect()
}

/// O material provisório de um pedido: o do projeto, se ele já é igual; senão, um novo.
fn material_provisorio(tx: &mut Tx<'_>, p: &PedidoDeMaterial) -> Id<Material> {
    let (cor, textura, aparencia) = match p.origem.and_then(|id| tx.projeto().materiais().obter(id))
    {
        Some(origem) => (origem.cor, origem.textura, origem.aparencia.clone()),
        None => (None, None, None),
    };
    let sufixo = if p.tem_veio {
        " · com veio"
    } else {
        " · sem veio"
    };
    let com_sufixo = format!("{}{sufixo}", p.nome);
    let existente = tx
        .projeto()
        .materiais()
        .iter()
        .find(|(_, m)| {
            m.codigo == CODIGO_A_DEFINIR_DESENHO
                && matches!(
                    &m.tipo,
                    TipoMaterial::Chapa { espessura, tem_veio, .. }
                        if *espessura == p.espessura && *tem_veio == p.tem_veio
                )
                && m.cor == cor
                && m.textura == textura
                && m.aparencia == aparencia
                && (m.nome == p.nome || m.nome.starts_with(&com_sufixo))
        })
        .map(|(id, _)| id);
    if let Some(id) = existente {
        return id;
    }
    let nome = nome_livre(tx, &p.nome, sufixo);
    tx.inserir(Material {
        nome,
        codigo: CODIGO_A_DEFINIR_DESENHO.to_string(),
        revisao: 0,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: p.espessura,
            comprimento: Medida::de_decimos(COMPRIMENTO_DA_CHAPA_PROVISORIA_MM * 10),
            largura: Medida::de_decimos(LARGURA_DA_CHAPA_PROVISORIA_MM * 10),
            tem_veio: p.tem_veio,
            refilo: Medida::ZERO,
        },
        cor,
        textura,
        aparencia,
    })
}

/// O nome do material novo, com a regra do importador: a base se está livre; senão base mais o sufixo; senão com
/// " (2)", " (3)"...
fn nome_livre(tx: &Tx<'_>, base: &str, sufixo: &str) -> String {
    let em_uso = |n: &str| tx.projeto().materiais().iter().any(|(_, m)| m.nome == n);
    if !em_uso(base) {
        return base.to_string();
    }
    let com_sufixo = format!("{base}{sufixo}");
    if !em_uso(&com_sufixo) {
        return com_sufixo;
    }
    let mut k = 2;
    loop {
        let nome = format!("{com_sufixo} ({k})");
        if !em_uso(&nome) {
            return nome;
        }
        k += 1;
    }
}
