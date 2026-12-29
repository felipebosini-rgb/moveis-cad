//! O painel "A DEFINIR" (PR 9b, item 6): as pendências do caderno, por objeto, com o campo, o
//! motivo e a prancha. Clicar numa pendência seleciona o objeto e o enquadra na planta; altura e
//! peitoril de parede ou abertura abrem o painel de propriedades (quem abre é a janela).
//!
//! As etiquetas de um objeto e o nível dele são casados por tipo (`NomeTabela`): cada tabela tem
//! o seu tipo. Nada aqui inventa dado: só tira uma marca.

use cad2d::caderno::{self, Pendencia, TipoDePendencia};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Cobertura, Comodo, Escada, Etiqueta, Forro, Id, IdQualquer,
    Laje, Movel, Nivel, NomeTabela, ObjetoMalha, Parede, Pilar, Piso, Ponto, Projeto, TipoAbertura,
    Viga,
};

use super::Sessao;
use super::a_conferir::tem_marca_a_conferir;
use super::planta_modelo::CamposADefinir;
use crate::medida::formatar_mm;
use crate::selecao::Item;

/// Uma linha do painel A DEFINIR: a pendência do caderno e o que a tela pode fazer com ela.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaADefinir {
    pub pendencia: Pendencia,
    /// O nível do objeto, se o objeto tem nível.
    pub nivel: Option<Id<Nivel>>,
    /// A planta seleciona o objeto. Cômodo, piso, forro e nível não são selecionáveis na planta.
    pub selecionavel: bool,
    /// Altura ou peitoril de parede ou abertura: abre o painel de propriedades do objeto.
    pub abre_propriedades: bool,
    /// A pendência é a marca "A CONFERIR" que veio do Revit: ela sai pela lista "A conferir", e não por aqui.
    pub a_conferir: bool,
    /// O valor em mm que o clique "Confirmar" grava sem mudar. `Some` só para a altura ou o peitoril
    /// de uma abertura que leva a marca "A DEFINIR" desse campo; parede fica de fora (`None`).
    pub confirmar: Option<f64>,
    /// Qual abertura é a linha, para a lista dizer a porta ou a janela certa: "Porta de 800 x 2100
    /// mm, a 1500 mm do início da parede (Térreo)". `Some` junto com `confirmar`; senão `None`.
    pub qual: Option<String>,
}

/// Qual é a abertura, em texto para a lista: o tipo, as medidas, a posição na parede e o nível
/// entre parênteses (sem parênteses se o nível não existe). Janela leva o peitoril depois da altura.
pub(super) fn qual_e_a_abertura(
    projeto: &Projeto,
    objeto: IdQualquer,
    nivel: Option<Id<Nivel>>,
) -> Option<String> {
    let a = projeto
        .aberturas()
        .obter(Id::<Abertura>::de_uuid(objeto.id))?;
    let tipo = match a.tipo {
        TipoAbertura::Porta => "Porta",
        TipoAbertura::Janela => "Janela",
        TipoAbertura::Vao => "Vão",
    };
    // `formatar_mm` traz o " mm": só o primeiro número o perde, para o "mm" aparecer uma vez.
    let largura = formatar_mm(a.largura);
    let largura = largura.trim_end_matches(" mm");
    let altura = formatar_mm(a.altura);
    let peitoril = match a.tipo {
        TipoAbertura::Janela => format!(", peitoril {}", formatar_mm(a.peitoril)),
        TipoAbertura::Porta | TipoAbertura::Vao => String::new(),
    };
    let posicao = formatar_mm(a.posicao);
    let nivel = nivel
        .and_then(|n| projeto.niveis().obter(n))
        .map(|n| format!(" ({})", n.nome))
        .unwrap_or_default();
    Some(format!(
        "{tipo} de {largura} x {altura}{peitoril}, a {posicao} do início da parede{nivel}"
    ))
}

/// O nível de uma parede: o próprio, ou o do ambiente, ou o mais baixo (como a planta e o caderno).
fn nivel_da_parede(projeto: &Projeto, parede: &Parede) -> Option<Id<Nivel>> {
    projeto
        .vista()
        .nivel_da_parede(parede)
        .or_else(|| projeto.vista().nivel_mais_baixo())
}

/// As etiquetas que o objeto leva, pelo casamento do tipo (`None` se o objeto não existe ou não
/// tem etiquetas, como o ferragem ou o material).
pub(crate) fn etiquetas_do_objeto(
    projeto: &Projeto,
    objeto: IdQualquer,
) -> Option<&[Id<Etiqueta>]> {
    let u = objeto.id;
    match objeto.tabela {
        NomeTabela::Niveis => projeto
            .obter(Id::<Nivel>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Ambientes => projeto
            .obter(Id::<Ambiente>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Paredes => projeto
            .obter(Id::<Parede>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Aberturas => projeto
            .obter(Id::<Abertura>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Comodos => projeto
            .obter(Id::<Comodo>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Pisos => projeto
            .obter(Id::<Piso>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Forros => projeto
            .obter(Id::<Forro>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Pilares => projeto
            .obter(Id::<Pilar>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Vigas => projeto
            .obter(Id::<Viga>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Lajes => projeto
            .obter(Id::<Laje>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Coberturas => projeto
            .obter(Id::<Cobertura>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Escadas => projeto
            .obter(Id::<Escada>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Pontos => projeto
            .obter(Id::<Ponto>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Moveis => projeto
            .obter(Id::<Movel>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        NomeTabela::Malhas => projeto
            .obter(Id::<ObjetoMalha>::de_uuid(u))
            .map(|o| o.etiquetas.as_slice()),
        _ => None,
    }
}

/// O nível do objeto, pelo casamento do tipo: a cobertura, a laje, o pilar e a viga têm o seu; a
/// escada, o de saída; a parede, o da planta; a abertura, o da parede; o ponto, o da parede ou do
/// cômodo em que está; o objeto importado, o do ambiente (sem ele, o mais baixo). `None` se o objeto não tem nível (ou não existe).
pub(crate) fn nivel_do_objeto(projeto: &Projeto, objeto: IdQualquer) -> Option<Id<Nivel>> {
    let u = objeto.id;
    match objeto.tabela {
        NomeTabela::Niveis => projeto
            .niveis()
            .contem(Id::<Nivel>::de_uuid(u))
            .then(|| Id::de_uuid(u)),
        NomeTabela::Ambientes => projeto.obter(Id::<Ambiente>::de_uuid(u))?.nivel,
        NomeTabela::Paredes => {
            let p = projeto.obter(Id::<Parede>::de_uuid(u))?;
            nivel_da_parede(projeto, p)
        }
        NomeTabela::Aberturas => {
            let a = projeto.obter(Id::<Abertura>::de_uuid(u))?;
            let p = projeto.obter(a.parede)?;
            nivel_da_parede(projeto, p)
        }
        NomeTabela::Comodos => projeto.obter(Id::<Comodo>::de_uuid(u)).map(|c| c.nivel),
        NomeTabela::Pisos => {
            let piso = projeto.obter(Id::<Piso>::de_uuid(u))?;
            projeto.obter(piso.comodo).map(|c| c.nivel)
        }
        NomeTabela::Forros => {
            let forro = projeto.obter(Id::<Forro>::de_uuid(u))?;
            projeto.obter(forro.comodo).map(|c| c.nivel)
        }
        NomeTabela::Pilares => projeto.obter(Id::<Pilar>::de_uuid(u)).map(|o| o.nivel),
        NomeTabela::Vigas => projeto.obter(Id::<Viga>::de_uuid(u)).map(|o| o.nivel),
        NomeTabela::Lajes => projeto.obter(Id::<Laje>::de_uuid(u)).map(|o| o.nivel),
        NomeTabela::Coberturas => projeto.obter(Id::<Cobertura>::de_uuid(u)).map(|o| o.nivel),
        NomeTabela::Escadas => projeto
            .obter(Id::<Escada>::de_uuid(u))
            .map(|o| o.nivel_saida),
        NomeTabela::Pontos => {
            let ponto = projeto.obter(Id::<Ponto>::de_uuid(u))?;
            match ponto.apoio {
                ApoioDoPonto::Parede { parede, .. } => {
                    let p = projeto.obter(parede)?;
                    nivel_da_parede(projeto, p)
                }
                ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. } => {
                    projeto.obter(comodo).map(|c| c.nivel)
                }
            }
        }
        NomeTabela::Malhas => {
            let malha = projeto.obter(Id::<ObjetoMalha>::de_uuid(u))?;
            projeto
                .obter(malha.ambiente)
                .and_then(|a| a.nivel)
                .or_else(|| projeto.vista().nivel_mais_baixo())
        }
        _ => None,
    }
}

/// O item que a planta seleciona para este objeto (`None` para o que não é selecionável).
pub(crate) fn item_do_objeto(objeto: IdQualquer) -> Option<Item> {
    let u = objeto.id;
    Some(match objeto.tabela {
        NomeTabela::Paredes => Item::Parede(Id::de_uuid(u)),
        NomeTabela::Aberturas => Item::Abertura(Id::de_uuid(u)),
        NomeTabela::Pilares => Item::Pilar(Id::de_uuid(u)),
        NomeTabela::Vigas => Item::Viga(Id::de_uuid(u)),
        NomeTabela::Lajes => Item::Laje(Id::de_uuid(u)),
        NomeTabela::Escadas => Item::Escada(Id::de_uuid(u)),
        NomeTabela::Pontos => Item::Ponto(Id::de_uuid(u)),
        NomeTabela::Coberturas => Item::Cobertura(Id::de_uuid(u)),
        NomeTabela::Moveis => Item::Movel(Id::de_uuid(u)),
        NomeTabela::Malhas => Item::Decoracao(Id::de_uuid(u)),
        _ => return None,
    })
}

impl Sessao {
    /// As pendências do caderno na forma do painel A DEFINIR: cada uma com o nível e o que a tela
    /// pode fazer. Só lê o projeto.
    pub fn linhas_a_definir(&self) -> Vec<LinhaADefinir> {
        let projeto = &self.projeto;
        let mut linhas: Vec<LinhaADefinir> = caderno::pendencias(projeto)
            .into_iter()
            .map(|pendencia| {
                let objeto = pendencia.objeto;
                let nivel = objeto.and_then(|o| nivel_do_objeto(projeto, o));
                let selecionavel = objeto.and_then(item_do_objeto).is_some();
                let abre_propriedades = objeto.is_some_and(|o| {
                    matches!(o.tabela, NomeTabela::Paredes | NomeTabela::Aberturas)
                        && matches!(pendencia.campo.as_str(), "altura" | "peitoril")
                });
                let confirmar = objeto.and_then(|o| self.valor_a_confirmar(o, &pendencia.campo));
                let qual = match (confirmar, objeto) {
                    (Some(_), Some(o)) => qual_e_a_abertura(projeto, o, nivel),
                    _ => None,
                };
                let a_conferir = pendencia.tipo == TipoDePendencia::ItemNaoConferido
                    && objeto
                        .and_then(|o| etiquetas_do_objeto(projeto, o))
                        .is_some_and(|lista| tem_marca_a_conferir(projeto, lista));
                LinhaADefinir {
                    pendencia,
                    nivel,
                    a_conferir,
                    selecionavel,
                    abre_propriedades,
                    confirmar,
                    qual,
                }
            })
            .collect();
        // Quadro velho da arquitetura: uma linha sem objeto, como as pendências sem objeto (ver `quadros_velhos`).
        // O índice dos móveis não entra aqui: é da marcenaria.
        let arquitetura: Vec<_> = projeto
            .vista()
            .pranchas_em_ordem()
            .into_iter()
            .filter(|(_, p)| {
                caderno::caderno_da_prancha(&p.carimbo) == Some(caderno::TipoDeCaderno::Arquitetura)
            })
            .map(|(id, _)| id)
            .collect();
        linhas.extend(
            caderno::quadros_velhos_de(projeto, &arquitetura)
                .into_iter()
                .map(|q| LinhaADefinir {
                    pendencia: Pendencia {
                        tipo: TipoDePendencia::QuadroDesatualizado,
                        objeto: None,
                        campo: "quadro".to_owned(),
                        descricao: q.mensagem(),
                        motivo: "quadro gerado que não confere mais com o projeto".to_owned(),
                        prancha: q.nome_da_prancha.clone(),
                    },
                    nivel: None,
                    selecionavel: false,
                    abre_propriedades: false,
                    a_conferir: false,
                    confirmar: None,
                    qual: None,
                }),
        );
        linhas
    }

    /// O valor que "Confirmar" grava sem mudar: a altura ou o peitoril de uma abertura que leva a
    /// marca "A DEFINIR" do campo. Qualquer outro objeto ou campo não se confirma aqui (`None`).
    fn valor_a_confirmar(&self, objeto: IdQualquer, campo: &str) -> Option<f64> {
        if !matches!(objeto.tabela, NomeTabela::Aberturas) {
            return None;
        }
        let abertura = Id::<Abertura>::de_uuid(objeto.id);
        let marcados = self.campos_a_definir_da_abertura(abertura);
        let a = self.projeto.aberturas().obter(abertura)?;
        match campo {
            "altura" if marcados.altura => Some(a.altura),
            "peitoril" if marcados.peitoril => Some(a.peitoril),
            _ => None,
        }
    }

    /// Confirma, sem mudar valor, só o campo da linha (a altura ou o peitoril da abertura). Linha sem
    /// `confirmar` recusa. Se a medida gravada agora difere da que a lista mostrou, recusa e nada muda.
    pub fn confirmar_linha_a_definir(&mut self, linha: &LinhaADefinir) -> Result<(), String> {
        let recusa = || "Essa pendência não se confirma aqui.".to_owned();
        let (Some(valor), Some(objeto)) = (linha.confirmar, linha.pendencia.objeto) else {
            return Err(recusa());
        };
        if !matches!(objeto.tabela, NomeTabela::Aberturas) {
            return Err(recusa());
        }
        let abertura = Id::<Abertura>::de_uuid(objeto.id);
        let campos = match linha.pendencia.campo.as_str() {
            "altura" => CamposADefinir {
                altura: true,
                peitoril: false,
            },
            "peitoril" => CamposADefinir {
                altura: false,
                peitoril: true,
            },
            _ => return Err(recusa()),
        };
        let gravado = self
            .projeto
            .aberturas()
            .obter(abertura)
            .ok_or_else(|| "Essa abertura não existe mais.".to_owned())?;
        let medida_agora = if campos.altura {
            gravado.altura
        } else {
            gravado.peitoril
        };
        if (medida_agora - valor).abs() > 1e-6 {
            return Err("A medida mudou: abra a lista de novo.".to_owned());
        }
        self.confirmar_campos_da_abertura(abertura, campos)
    }

    /// Seleciona o objeto da pendência na planta (a seleção da sessão, a mesma da vista 3D). Recusa
    /// o que a planta não seleciona (cômodo, piso, forro, nível) com a razão.
    pub fn selecionar_objeto_a_definir(&mut self, objeto: IdQualquer) -> Result<(), String> {
        let existe = etiquetas_do_objeto(&self.projeto, objeto).is_some()
            || nivel_do_objeto(&self.projeto, objeto).is_some();
        if !existe {
            return Err("Esse objeto não existe mais no projeto.".into());
        }
        let Some(item) = item_do_objeto(objeto) else {
            return Err(format!(
                "{} não se seleciona na planta: confira pela tela do nível ou do cômodo.",
                objeto.tabela.singular()
            ));
        };
        self.substituir_selecao_por_itens(vec![item]);
        Ok(())
    }

    /// Enquadra na planta os objetos selecionados que a vista gerada mostra. `false` se nenhum
    /// deles aparece na vista atual (outro nível ou outro seletor da planta).
    pub fn enquadrar_selecao_na_planta(&mut self) -> bool {
        self.planta_com(|p, m| p.enquadrar_objetos_do_modelo(m))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Agua, CaminhoDaEscada, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL,
        ETIQUETA_RECONHECIDO_DO_DWG, Fase, LadoReferencia, PontoPlanta, TipoAbertura, TipoDeEscada,
        TipoDePonto,
    };

    use crate::selecao::Item;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn marca_dwg() -> Etiqueta {
        Etiqueta {
            nome: ETIQUETA_RECONHECIDO_DO_DWG.into(),
            cor: [230, 126, 34],
            visivel: false,
        }
    }

    fn marca_perfil() -> Etiqueta {
        Etiqueta {
            nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
            cor: [0, 0, 0],
            visivel: false,
        }
    }

    /// Um objeto de cada tipo que o caderno olha, todos com a marca do DWG, e um segundo nível
    /// com uma parede marcada (para o nível do objeto não se confundir com o de outro nível).
    struct Cena {
        sessao: Sessao,
        terreo: Id<Nivel>,
        pavimento: Id<Nivel>,
        parede: Id<Parede>,
        abertura: Id<Abertura>,
        comodo: Id<Comodo>,
        piso: Id<Piso>,
        forro: Id<Forro>,
        ponto: Id<Ponto>,
        cobertura: Id<Cobertura>,
        laje: Id<Laje>,
        escada: Id<Escada>,
        parede_de_cima: Id<Parede>,
        marca: Id<Etiqueta>,
    }

    fn cena() -> Cena {
        let mut projeto = Projeto::novo("Teste A DEFINIR");
        let (ids, _) = projeto
            .transacao("montar", |tx| {
                let marca = tx.inserir(marca_dwg());
                let perfil = tx.inserir(marca_perfil());
                let terreo = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![marca],
                });
                let pavimento = tx.inserir(Nivel {
                    nome: "Pavimento 1".into(),
                    elevacao: 2700.0,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Planta".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(terreo),
                    etiquetas: vec![marca],
                    codigo: 0,
                });
                let parede = tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: pt(0.0, 0.0),
                    fim: pt(4000.0, 0.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![marca, perfil],
                });
                let abertura = tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Janela,
                    posicao: 500.0,
                    largura: 1000.0,
                    altura: 1100.0,
                    peitoril: 900.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let quadrado = vec![
                    pt(0.0, 0.0),
                    pt(3000.0, 0.0),
                    pt(3000.0, 3000.0),
                    pt(0.0, 3000.0),
                ];
                let comodo = tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel: terreo,
                    ambiente: Some(amb),
                    contorno: quadrado.clone(),
                    pe_direito: None,
                    etiquetas: vec![marca],
                    medidas_travadas: Vec::new(),
                });
                let piso = tx.inserir(Piso {
                    comodo,
                    acabamento: "Porcelanato".into(),
                    material: None,
                    espessura: 10.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let forro = tx.inserir(Forro {
                    comodo,
                    acabamento: "Gesso".into(),
                    material: None,
                    altura: 2600.0,
                    espessura: 20.0,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let ponto = tx.inserir(Ponto {
                    tipo: TipoDePonto::TomadaBaixa,
                    apoio: ApoioDoPonto::Parede {
                        parede,
                        posicao: 2000.0,
                        lado_referencia: true,
                    },
                    altura: Some(300.0),
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let cobertura = tx.inserir(Cobertura {
                    nivel: terreo,
                    contorno: quadrado.clone(),
                    aguas: vec![Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    }],
                    beiral: 300.0,
                    platibanda: None,
                    material: None,
                    acabamento: "Telha".into(),
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let laje = tx.inserir(Laje {
                    nome: "Laje".into(),
                    nivel: terreo,
                    ambiente: None,
                    material: None,
                    contorno: quadrado,
                    aberturas: vec![],
                    elevacao_topo: 0.0,
                    espessura: 120.0,
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let escada = tx.inserir(Escada {
                    nivel_saida: terreo,
                    nivel_chegada: pavimento,
                    caminho: CaminhoDaEscada::Reta {
                        inicio: pt(0.0, 0.0),
                        fim: pt(0.0, 3000.0),
                    },
                    largura: 900.0,
                    degraus: 16,
                    tipo: TipoDeEscada::Escada,
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                let parede_de_cima = tx.inserir(Parede {
                    ambiente: amb,
                    nivel: Some(pavimento),
                    inicio: pt(0.0, 0.0),
                    fim: pt(0.0, 3000.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![marca],
                });
                Ok((
                    terreo,
                    pavimento,
                    parede,
                    abertura,
                    comodo,
                    piso,
                    forro,
                    ponto,
                    cobertura,
                    laje,
                    escada,
                    parede_de_cima,
                    marca,
                ))
            })
            .unwrap();
        let (
            terreo,
            pavimento,
            parede,
            abertura,
            comodo,
            piso,
            forro,
            ponto,
            cobertura,
            laje,
            escada,
            parede_de_cima,
            marca,
        ) = ids;
        Cena {
            sessao: Sessao::com_projeto(projeto),
            terreo,
            pavimento,
            parede,
            abertura,
            comodo,
            piso,
            forro,
            ponto,
            cobertura,
            laje,
            escada,
            parede_de_cima,
            marca,
        }
    }

    fn obj<T>(tabela: NomeTabela, id: Id<T>) -> IdQualquer {
        IdQualquer {
            tabela,
            id: id.uuid(),
        }
    }

    #[test]
    fn etiquetas_do_objeto_casam_por_tipo_em_cada_tabela() {
        let c = cena();
        let p = c.sessao.projeto();
        let casos = [
            obj(NomeTabela::Niveis, c.terreo),
            obj(NomeTabela::Paredes, c.parede),
            obj(NomeTabela::Aberturas, c.abertura),
            obj(NomeTabela::Comodos, c.comodo),
            obj(NomeTabela::Pisos, c.piso),
            obj(NomeTabela::Forros, c.forro),
            obj(NomeTabela::Pontos, c.ponto),
            obj(NomeTabela::Coberturas, c.cobertura),
            obj(NomeTabela::Lajes, c.laje),
            obj(NomeTabela::Escadas, c.escada),
        ];
        for o in casos {
            let etiquetas =
                etiquetas_do_objeto(p, o).unwrap_or_else(|| panic!("{o} deveria ter etiquetas"));
            assert!(etiquetas.contains(&c.marca), "{o} leva a marca do DWG");
        }
        // Tabela sem etiquetas próprias (a ferragem) e objeto inexistente: nenhum.
        assert!(etiquetas_do_objeto(p, obj(NomeTabela::Ferragens, c.parede)).is_none());
        let fantasma: Id<Parede> = Id::novo();
        assert!(etiquetas_do_objeto(p, obj(NomeTabela::Paredes, fantasma)).is_none());
    }

    #[test]
    fn nivel_do_objeto_casa_o_nivel_de_cada_tipo() {
        let c = cena();
        let p = c.sessao.projeto();
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Niveis, c.pavimento)),
            Some(c.pavimento)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Paredes, c.parede)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Paredes, c.parede_de_cima)),
            Some(c.pavimento)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Aberturas, c.abertura)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Comodos, c.comodo)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Pisos, c.piso)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Forros, c.forro)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Pontos, c.ponto)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Coberturas, c.cobertura)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Lajes, c.laje)),
            Some(c.terreo)
        );
        // A escada pertence ao nível de saída.
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Escadas, c.escada)),
            Some(c.terreo)
        );
        assert_eq!(
            nivel_do_objeto(p, obj(NomeTabela::Ferragens, c.parede)),
            None
        );
    }

    #[test]
    fn linhas_trazem_nivel_selecao_e_propriedades() {
        let c = cena();
        let linhas = c.sessao.linhas_a_definir();
        // A parede tem a marca do perfil na altura: a linha abre o painel de propriedades.
        let da_parede_altura = linhas
            .iter()
            .find(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Paredes, c.parede))
                    && l.pendencia.campo == "altura"
            })
            .expect("a altura da parede do perfil está na lista");
        assert!(da_parede_altura.abre_propriedades);
        assert!(da_parede_altura.selecionavel);
        assert_eq!(da_parede_altura.nivel, Some(c.terreo));
    }

    #[test]
    fn selecionar_pendencia_seleciona_o_item_da_planta() {
        let mut c = cena();
        c.sessao
            .selecionar_objeto_a_definir(obj(NomeTabela::Paredes, c.parede))
            .expect("a parede se seleciona");
        let itens: Vec<Item> = c.sessao.selecao().itens().collect();
        assert_eq!(itens, vec![Item::Parede(c.parede)]);
        let recusa = c
            .sessao
            .selecionar_objeto_a_definir(obj(NomeTabela::Comodos, c.comodo))
            .unwrap_err();
        assert!(recusa.contains("não se seleciona"), "{recusa}");
    }

    /// A cena com uma porta de 800 x 2100 (peitoril 0) na parede do perfil, marcada com `marcas`.
    /// Devolve a cena e a porta.
    fn cena_com_porta(marcas: &[&str]) -> (Cena, Id<Abertura>) {
        let mut c = cena();
        let parede = c.parede;
        let (porta, _) = c
            .sessao
            .projeto
            .transacao("porta", |tx| {
                let etiquetas: Vec<Id<Etiqueta>> = marcas
                    .iter()
                    .map(|nome| {
                        tx.inserir(Etiqueta {
                            nome: (*nome).into(),
                            cor: [255, 0, 0],
                            visivel: true,
                        })
                    })
                    .collect();
                Ok(tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Porta,
                    posicao: 1000.0,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas,
                }))
            })
            .unwrap();
        (c, porta)
    }

    /// A linha da lista para a pendência `campo` da abertura.
    fn linha_de(s: &Sessao, abertura: Id<Abertura>, campo: &str) -> LinhaADefinir {
        s.linhas_a_definir()
            .into_iter()
            .find(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Aberturas, abertura))
                    && l.pendencia.campo == campo
            })
            .expect("a pendência está na lista")
    }

    #[test]
    fn linha_da_altura_de_porta_marcada_traz_o_valor_para_confirmar() {
        let (c, porta) = cena_com_porta(&[ETIQUETA_A_DEFINIR_ALTURA]);
        assert_eq!(linha_de(&c.sessao, porta, "altura").confirmar, Some(2100.0));
        // Parede marcada: não se confirma aqui.
        let da_parede = c
            .sessao
            .linhas_a_definir()
            .into_iter()
            .find(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Paredes, c.parede))
                    && l.pendencia.campo == "altura"
            })
            .expect("a altura da parede do perfil está na lista");
        assert_eq!(da_parede.confirmar, None);
    }

    #[test]
    fn confirmar_a_linha_tira_so_a_marca_dela_e_nao_mexe_no_peitoril() {
        let (mut c, porta) =
            cena_com_porta(&[ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL]);
        let da_altura = linha_de(&c.sessao, porta, "altura");
        c.sessao.confirmar_linha_a_definir(&da_altura).unwrap();
        let p = c.sessao.projeto();
        let a = p.aberturas().obter(porta).unwrap();
        assert_eq!(a.altura, 2100.0, "o valor não muda");
        assert!(!p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_ALTURA));
        assert!(p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL));
        // A linha da altura some; a do peitoril continua na lista.
        let depois = c.sessao.linhas_a_definir();
        let sobrou = |campo: &str| {
            depois.iter().any(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Aberturas, porta))
                    && l.pendencia.campo == campo
            })
        };
        assert!(!sobrou("altura"));
        assert!(sobrou("peitoril"));
    }

    #[test]
    fn valor_mudado_depois_de_listar_e_recusado_e_nada_muda() {
        let (mut c, porta) = cena_com_porta(&[ETIQUETA_A_DEFINIR_ALTURA]);
        let da_altura = linha_de(&c.sessao, porta, "altura");
        c.sessao
            .projeto
            .transacao("mudar a altura", |tx| {
                tx.alterar(porta, |a| a.altura = 2000.0)
            })
            .unwrap();
        let erro = c.sessao.confirmar_linha_a_definir(&da_altura).unwrap_err();
        assert_eq!(erro, "A medida mudou: abra a lista de novo.");
        let p = c.sessao.projeto();
        let a = p.aberturas().obter(porta).unwrap();
        assert_eq!(a.altura, 2000.0);
        assert!(
            p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_ALTURA),
            "a marca fica"
        );
    }

    #[test]
    fn linha_sem_confirmar_e_recusada_e_a_parede_nao_se_confirma_aqui() {
        let mut c = cena();
        let da_parede = c
            .sessao
            .linhas_a_definir()
            .into_iter()
            .find(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Paredes, c.parede))
                    && l.pendencia.campo == "altura"
            })
            .expect("a altura da parede do perfil está na lista");
        let erro = c.sessao.confirmar_linha_a_definir(&da_parede).unwrap_err();
        assert_eq!(erro, "Essa pendência não se confirma aqui.");
        let p = c.sessao.projeto();
        let w = p.paredes().obter(c.parede).unwrap();
        assert!(p.campo_a_definir(&w.etiquetas, ETIQUETA_A_DEFINIR_ALTURA));
    }

    #[test]
    fn confirmar_a_altura_da_porta_tira_a_pendencia_do_caderno() {
        let (mut c, porta) = cena_com_porta(&[ETIQUETA_A_DEFINIR_ALTURA]);
        let da_altura = linha_de(&c.sessao, porta, "altura");
        c.sessao.confirmar_linha_a_definir(&da_altura).unwrap();
        let pendencias = cad2d::caderno::pendencias(c.sessao.projeto());
        assert!(
            !pendencias.iter().any(|p| {
                p.objeto == Some(obj(NomeTabela::Aberturas, porta)) && p.campo == "altura"
            }),
            "a altura da porta saiu do caderno"
        );
    }

    #[test]
    fn qual_da_porta_diz_tipo_medidas_posicao_e_nivel() {
        let (c, porta) = cena_com_porta(&[ETIQUETA_A_DEFINIR_ALTURA]);
        assert_eq!(
            linha_de(&c.sessao, porta, "altura").qual.as_deref(),
            Some("Porta de 800 x 2100 mm, a 1000 mm do início da parede (Térreo)")
        );
    }

    #[test]
    fn tres_portas_no_mesmo_projeto_tem_qual_diferentes() {
        let mut c = cena();
        let parede = c.parede;
        let (portas, _) = c
            .sessao
            .projeto
            .transacao("portas", |tx| {
                let marca = tx.inserir(marca_perfil());
                let ids: Vec<Id<Abertura>> = [500.0, 1500.0, 2500.0]
                    .into_iter()
                    .map(|posicao| {
                        tx.inserir(Abertura {
                            parede,
                            tipo: TipoAbertura::Porta,
                            posicao,
                            largura: 800.0,
                            altura: 2100.0,
                            peitoril: 0.0,
                            sentido: None,
                            detalhe: None,
                            fase: Fase::Existente,
                            etiquetas: vec![marca],
                        })
                    })
                    .collect();
                Ok(ids)
            })
            .unwrap();
        let quais: Vec<String> = portas
            .iter()
            .map(|p| {
                linha_de(&c.sessao, *p, "altura")
                    .qual
                    .expect("a porta traz o qual")
            })
            .collect();
        assert_ne!(quais[0], quais[1]);
        assert_ne!(quais[1], quais[2]);
        assert_ne!(quais[0], quais[2]);
        assert!(
            quais[1].starts_with("Porta de 800 x 2100 mm, a 1500 mm"),
            "{quais:?}"
        );
    }

    #[test]
    fn qual_da_janela_leva_o_peitoril_depois_da_altura() {
        let mut c = cena();
        let parede = c.parede;
        let (janela, _) = c
            .sessao
            .projeto
            .transacao("janela", |tx| {
                let altura = tx.inserir(marca_perfil());
                let peitoril = tx.inserir(Etiqueta {
                    nome: ETIQUETA_A_DEFINIR_PEITORIL.into(),
                    cor: [0, 0, 0],
                    visivel: false,
                });
                Ok(tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Janela,
                    posicao: 500.0,
                    largura: 1000.0,
                    altura: 1100.0,
                    peitoril: 900.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![altura, peitoril],
                }))
            })
            .unwrap();
        assert_eq!(
            linha_de(&c.sessao, janela, "peitoril").qual.as_deref(),
            Some(
                "Janela de 1000 x 1100 mm, peitoril 900 mm, a 500 mm do início da parede (Térreo)"
            )
        );
    }

    #[test]
    fn linha_de_parede_nao_traz_qual() {
        let c = cena();
        let da_parede = c
            .sessao
            .linhas_a_definir()
            .into_iter()
            .find(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Paredes, c.parede))
                    && l.pendencia.campo == "altura"
            })
            .expect("a altura da parede do perfil está na lista");
        assert_eq!(da_parede.confirmar, None);
        assert_eq!(da_parede.qual, None);
    }

    #[test]
    fn enquadrar_sem_selecao_nao_enquadra_nada() {
        let mut c = cena();
        assert!(!c.sessao.enquadrar_selecao_na_planta());
    }

    #[test]
    fn enquadrar_o_objeto_selecionado_muda_a_vista_da_planta() {
        let mut c = cena();
        // A planta padrão é o desenho livre: o objeto do modelo só aparece na planta gerada.
        c.sessao
            .planta_com(|p, m| p.escolher_vista(m, crate::planta::OpcaoDeVista::Planta, None))
            .expect("a planta do nível escolhe");
        let antes = c.sessao.planta_com(|p, _| *p.visao());
        c.sessao
            .selecionar_objeto_a_definir(obj(NomeTabela::Paredes, c.parede))
            .unwrap();
        assert!(
            c.sessao.enquadrar_selecao_na_planta(),
            "a parede aparece na planta gerada"
        );
        let depois = c.sessao.planta_com(|p, _| *p.visao());
        assert_ne!(antes, depois, "a vista muda para enquadrar a parede");
    }
}
