//! O painel "A DEFINIR" (PR 9b, item 6): as pendências do caderno, por objeto, com o campo, o
//! motivo e a prancha. Clicar numa pendência seleciona o objeto e o enquadra na planta; altura e
//! peitoril de parede ou abertura abrem o painel de propriedades (quem abre é a janela).
//!
//! Conferir tira a marca "Reconhecido do DWG" (`ETIQUETA_RECONHECIDO_DO_DWG`) de um objeto, ou de
//! todos os objetos de um nível, numa transação só (um passo de desfazer). Depois de conferir, a
//! lista não mostra mais o objeto, e o PDF final libera quando não sobra pendência.
//!
//! As etiquetas de um objeto e o nível dele são casados por tipo (`NomeTabela`): cada tabela tem
//! o seu tipo. Nada aqui inventa dado: só tira uma marca.

use cad2d::caderno::{self, Pendencia};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Cobertura, Comodo, ETIQUETA_RECONHECIDO_DO_DWG, Erro, Escada,
    Etiqueta, Forro, Id, IdQualquer, Laje, Movel, Nivel, NomeTabela, Parede, Pilar, Piso, Ponto,
    Projeto, Tx, Viga,
};

use super::Sessao;
use crate::selecao::Item;

/// Uma linha do painel A DEFINIR: a pendência do caderno e o que a tela pode fazer com ela.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaADefinir {
    pub pendencia: Pendencia,
    /// O nível do objeto (para "Conferir nível inteiro"), se o objeto tem nível.
    pub nivel: Option<Id<Nivel>>,
    /// O objeto leva a marca "Reconhecido do DWG": cabe "Conferido" e, com nível, "Conferir nível".
    pub reconhecido_do_dwg: bool,
    /// A planta seleciona o objeto. Cômodo, piso, forro e nível não são selecionáveis na planta.
    pub selecionavel: bool,
    /// Altura ou peitoril de parede ou abertura: abre o painel de propriedades do objeto.
    pub abre_propriedades: bool,
}

/// A marca "Reconhecido do DWG" dos objetos: os `Id` das etiquetas com esse nome.
fn marcas_do_dwg(projeto: &Projeto) -> Vec<Id<Etiqueta>> {
    projeto
        .etiquetas()
        .iter()
        .filter(|(_, e)| e.nome.trim() == ETIQUETA_RECONHECIDO_DO_DWG)
        .map(|(id, _)| id)
        .collect()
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
        _ => None,
    }
}

/// O nível do objeto, pelo casamento do tipo: a cobertura, a laje, o pilar e a viga têm o seu; a
/// escada, o de saída; a parede, o da planta; a abertura, o da parede; o ponto, o da parede ou do
/// cômodo em que está. `None` se o objeto não tem nível (ou não existe).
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
        _ => return None,
    })
}

/// As marcas do DWG que o objeto leva.
fn marcas_do_dwg_no_objeto(
    projeto: &Projeto,
    objeto: IdQualquer,
    marcas: &[Id<Etiqueta>],
) -> Vec<Id<Etiqueta>> {
    etiquetas_do_objeto(projeto, objeto)
        .unwrap_or(&[])
        .iter()
        .copied()
        .filter(|e| marcas.contains(e))
        .collect()
}

/// Todos os objetos do projeto que levam alguma das marcas (qualquer tipo com etiquetas).
fn objetos_com_marca(projeto: &Projeto, marcas: &[Id<Etiqueta>]) -> Vec<IdQualquer> {
    let mut achados = Vec::new();
    let tem = |etiquetas: &[Id<Etiqueta>]| etiquetas.iter().any(|e| marcas.contains(e));
    macro_rules! varrer {
        ($($metodo:ident => $tabela:ident),* $(,)?) => {
            $(
                for (id, o) in projeto.$metodo().iter() {
                    if tem(&o.etiquetas) {
                        achados.push(IdQualquer { tabela: NomeTabela::$tabela, id: id.uuid() });
                    }
                }
            )*
        };
    }
    varrer!(
        niveis => Niveis,
        ambientes => Ambientes,
        paredes => Paredes,
        aberturas => Aberturas,
        comodos => Comodos,
        pisos => Pisos,
        forros => Forros,
        pilares => Pilares,
        vigas => Vigas,
        lajes => Lajes,
        coberturas => Coberturas,
        escadas => Escadas,
        pontos => Pontos,
        moveis => Moveis,
    );
    achados
}

/// Tira as marcas dadas das etiquetas do objeto, dentro da transação (o `Tx` já tem o objeto).
fn tirar_etiquetas(
    tx: &mut Tx<'_>,
    objeto: IdQualquer,
    marcas: &[Id<Etiqueta>],
) -> Result<(), Erro> {
    let u = objeto.id;
    macro_rules! tirar {
        ($tipo:ty) => {
            tx.alterar(Id::<$tipo>::de_uuid(u), |o| {
                o.etiquetas.retain(|e| !marcas.contains(e))
            })?
        };
    }
    match objeto.tabela {
        NomeTabela::Niveis => tirar!(Nivel),
        NomeTabela::Ambientes => tirar!(Ambiente),
        NomeTabela::Paredes => tirar!(Parede),
        NomeTabela::Aberturas => tirar!(Abertura),
        NomeTabela::Comodos => tirar!(Comodo),
        NomeTabela::Pisos => tirar!(Piso),
        NomeTabela::Forros => tirar!(Forro),
        NomeTabela::Pilares => tirar!(Pilar),
        NomeTabela::Vigas => tirar!(Viga),
        NomeTabela::Lajes => tirar!(Laje),
        NomeTabela::Coberturas => tirar!(Cobertura),
        NomeTabela::Escadas => tirar!(Escada),
        NomeTabela::Pontos => tirar!(Ponto),
        NomeTabela::Moveis => tirar!(Movel),
        _ => {}
    }
    Ok(())
}

impl Sessao {
    /// As pendências do caderno na forma do painel A DEFINIR: cada uma com o nível, a marca do DWG
    /// e o que a tela pode fazer. Só lê o projeto.
    pub fn linhas_a_definir(&self) -> Vec<LinhaADefinir> {
        let projeto = &self.projeto;
        let marcas = marcas_do_dwg(projeto);
        caderno::pendencias(projeto)
            .into_iter()
            .map(|pendencia| {
                let objeto = pendencia.objeto;
                let nivel = objeto.and_then(|o| nivel_do_objeto(projeto, o));
                let reconhecido_do_dwg = objeto
                    .is_some_and(|o| !marcas_do_dwg_no_objeto(projeto, o, &marcas).is_empty());
                let selecionavel = objeto.and_then(item_do_objeto).is_some();
                let abre_propriedades = objeto.is_some_and(|o| {
                    matches!(o.tabela, NomeTabela::Paredes | NomeTabela::Aberturas)
                        && matches!(pendencia.campo.as_str(), "altura" | "peitoril")
                });
                LinhaADefinir {
                    pendencia,
                    nivel,
                    reconhecido_do_dwg,
                    selecionavel,
                    abre_propriedades,
                }
            })
            .collect()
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

    /// "Conferido" no objeto: tira a marca "Reconhecido do DWG" dele, numa transação só. `Ok(0)`
    /// se o objeto não tem a marca (nada a gravar).
    pub fn conferir_objeto_a_definir(&mut self, objeto: IdQualquer) -> Result<usize, String> {
        let marcas = marcas_do_dwg(&self.projeto);
        let marcas_do_objeto = marcas_do_dwg_no_objeto(&self.projeto, objeto, &marcas);
        if marcas_do_objeto.is_empty() {
            self.mensagem = "Nada a conferir neste objeto.".into();
            return Ok(0);
        }
        self.conferir_marcas(vec![(objeto, marcas_do_objeto)])
    }

    /// "Conferir nível inteiro": tira a marca "Reconhecido do DWG" de todo objeto do nível, numa
    /// transação só (um passo de desfazer). `Ok(0)` se não há marca no nível.
    pub fn conferir_nivel_a_definir(&mut self, nivel: Id<Nivel>) -> Result<usize, String> {
        if !self.projeto.niveis().contem(nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        let marcas = marcas_do_dwg(&self.projeto);
        let alvos: Vec<(IdQualquer, Vec<Id<Etiqueta>>)> = objetos_com_marca(&self.projeto, &marcas)
            .into_iter()
            .filter(|o| nivel_do_objeto(&self.projeto, *o) == Some(nivel))
            .map(|o| (o, marcas_do_dwg_no_objeto(&self.projeto, o, &marcas)))
            .filter(|(_, m)| !m.is_empty())
            .collect();
        if alvos.is_empty() {
            self.mensagem = "Nada a conferir neste nível.".into();
            return Ok(0);
        }
        self.conferir_marcas(alvos)
    }

    /// Grava a retirada das marcas, dos objetos dados, numa transação. Devolve quantos objetos.
    fn conferir_marcas(
        &mut self,
        alvos: Vec<(IdQualquer, Vec<Id<Etiqueta>>)>,
    ) -> Result<usize, String> {
        let quantos = alvos.len();
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Conferir valor reconhecido do DWG", |tx| {
                for (objeto, marcas) in &alvos {
                    tirar_etiquetas(tx, *objeto, marcas)?;
                }
                Ok(())
            })
        })?;
        self.mensagem = if quantos == 1 {
            "1 objeto conferido.".into()
        } else {
            format!("{quantos} objetos conferidos.")
        };
        Ok(quantos)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Agua, CaminhoDaEscada, ETIQUETA_A_DEFINIR_ALTURA, Fase, LadoReferencia, PontoPlanta,
        TipoAbertura, TipoDeEscada, TipoDePonto,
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
    /// com uma parede marcada (para "Conferir nível inteiro" não tocar nela).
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
    fn linhas_marcam_reconhecido_nivel_selecao_e_propriedades() {
        let c = cena();
        let linhas = c.sessao.linhas_a_definir();
        // A parede tem a marca do DWG e a do perfil: a linha da altura abre o painel de propriedades.
        let da_parede_altura = linhas
            .iter()
            .find(|l| {
                l.pendencia.objeto == Some(obj(NomeTabela::Paredes, c.parede))
                    && l.pendencia.campo == "altura"
            })
            .expect("a altura da parede do perfil está na lista");
        assert!(da_parede_altura.abre_propriedades);
        assert!(da_parede_altura.selecionavel);
        assert!(da_parede_altura.reconhecido_do_dwg);
        assert_eq!(da_parede_altura.nivel, Some(c.terreo));
        // Cômodo não se seleciona na planta; a linha diz isso e não abre propriedades.
        let do_comodo = linhas
            .iter()
            .find(|l| l.pendencia.objeto == Some(obj(NomeTabela::Comodos, c.comodo)))
            .expect("o cômodo com marca do DWG está na lista");
        assert!(!do_comodo.selecionavel);
        assert!(!do_comodo.abre_propriedades);
        assert!(do_comodo.reconhecido_do_dwg);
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

    #[test]
    fn conferido_no_objeto_tira_so_a_marca_do_dwg_numa_transacao_e_desfaz() {
        let mut c = cena();
        let parede = obj(NomeTabela::Paredes, c.parede);
        assert_eq!(c.sessao.conferir_objeto_a_definir(parede), Ok(1));
        let etiquetas = etiquetas_do_objeto(c.sessao.projeto(), parede).unwrap();
        assert!(!etiquetas.contains(&c.marca), "a marca do DWG saiu");
        assert_eq!(etiquetas.len(), 1, "a marca do perfil fica");
        // Uma transação só: um desfazer volta a parede inteira.
        assert!(c.sessao.desfazer().is_some());
        assert!(
            etiquetas_do_objeto(c.sessao.projeto(), parede)
                .unwrap()
                .contains(&c.marca)
        );
        // Depois do desfazer a marca volta: conferir de novo tira; de novo, não há o que tirar.
        assert_eq!(c.sessao.conferir_objeto_a_definir(parede), Ok(1));
        assert_eq!(c.sessao.conferir_objeto_a_definir(parede), Ok(0));
    }

    #[test]
    fn conferir_nivel_inteiro_tira_as_marcas_do_nivel_e_nao_as_de_outro() {
        let mut c = cena();
        let antes = c.sessao.linhas_a_definir().len();
        let quantos = c
            .sessao
            .conferir_nivel_a_definir(c.terreo)
            .expect("o térreo confere");
        // Térreo: o nível, o ambiente, a parede, a abertura, o cômodo, o piso, o forro, o ponto, a
        // cobertura, a laje e a escada (de saída no térreo). A parede do pavimento fica.
        assert_eq!(quantos, 11);
        let p = c.sessao.projeto();
        assert!(
            !etiquetas_do_objeto(p, obj(NomeTabela::Niveis, c.terreo))
                .unwrap()
                .contains(&c.marca)
        );
        assert!(
            !etiquetas_do_objeto(p, obj(NomeTabela::Escadas, c.escada))
                .unwrap()
                .contains(&c.marca)
        );
        // A parede do pavimento segue marcada: é de outro nível.
        assert!(
            etiquetas_do_objeto(p, obj(NomeTabela::Paredes, c.parede_de_cima))
                .unwrap()
                .contains(&c.marca)
        );
        assert!(c.sessao.linhas_a_definir().len() < antes);
        // Uma transação: um desfazer devolve todas as marcas do térreo.
        assert!(c.sessao.desfazer().is_some());
        let p = c.sessao.projeto();
        assert!(
            etiquetas_do_objeto(p, obj(NomeTabela::Paredes, c.parede))
                .unwrap()
                .contains(&c.marca)
        );
        assert!(
            etiquetas_do_objeto(p, obj(NomeTabela::Escadas, c.escada))
                .unwrap()
                .contains(&c.marca)
        );
    }

    #[test]
    fn conferir_tira_a_pendencia_e_libera_o_pdf_quando_nao_sobra_nada() {
        // Um projeto só com uma parede marcada do DWG: conferir a parede libera o PDF final.
        let mut projeto = Projeto::novo("Mínimo");
        projeto
            .transacao("parede", |tx| {
                let marca = tx.inserir(marca_dwg());
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Planta".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 0,
                });
                tx.inserir(Parede {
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
                    etiquetas: vec![marca],
                });
                Ok(())
            })
            .unwrap();
        let parede = projeto.paredes().iter().next().map(|(id, _)| id).unwrap();
        let mut sessao = Sessao::com_projeto(projeto);
        let antes = sessao.linhas_a_definir();
        assert!(antes.iter().any(|l| l.reconhecido_do_dwg));
        assert!(caderno::pode_exportar_pdf_final(sessao.projeto()).is_err());
        sessao
            .conferir_objeto_a_definir(obj(NomeTabela::Paredes, parede))
            .unwrap();
        assert!(
            sessao
                .linhas_a_definir()
                .iter()
                .all(|l| !l.reconhecido_do_dwg),
            "a marca do DWG saiu da lista"
        );
        assert!(caderno::pode_exportar_pdf_final(sessao.projeto()).is_ok());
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
