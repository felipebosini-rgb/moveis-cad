//! Móveis: um `IfcFurniture` por móvel, com as chapas como `IfcPlate` agregados (modo
//! `partes`) ou todas num só corpo (modo `corpo_unico`).

use std::collections::BTreeSet;

use modelo::{Id, Material, Movel, Transformacao, Veio};

use crate::construtor::{ChaveNivel, Construtor, Valor, lista, na_faixa};
use crate::perfil::ModoMoveis;
use crate::step::{guid_derivado, guid_ifc, rotulo, texto};

/// Medida de chapa que não passa de zero (ou que arredonda para zero na escrita).
const MEDIDA_MINIMA_MM: f64 = modelo::TOLERANCIA_POLIGONO;

fn transformacao_na_faixa(t: &Transformacao) -> bool {
    na_faixa(&t.translacao)
}

impl Construtor<'_> {
    pub fn moveis(&mut self) {
        let projeto = self.projeto;
        self.contagens.ferragens_omitidas = if self.perfil.incluir.moveis {
            projeto.ferragens().len()
        } else {
            0
        };
        if !self.perfil.incluir.moveis {
            return;
        }
        for (id, movel) in projeto.moveis().iter() {
            let Some(ambiente) = projeto.obter(movel.ambiente) else {
                self.aviso(
                    "IF009",
                    format!(
                        "{}: móvel de um ambiente que não existe: ficou de fora",
                        movel.nome
                    ),
                );
                continue;
            };
            let chapas_na_faixa = projeto
                .chapas_do_movel(id)
                .all(|(_, c)| transformacao_na_faixa(&c.posicao));
            if !transformacao_na_faixa(&movel.posicao) || !chapas_na_faixa {
                self.aviso(
                    "IF011",
                    format!(
                        "{}: tem posição acima de 1.000 km (ou não numérica); ficou de fora",
                        movel.nome
                    ),
                );
                continue;
            }
            let chave = self.chave_do_nivel(movel.ambiente);
            self.movel(id, movel, chave, &ambiente.nome.clone());
        }
    }

    fn movel(&mut self, id: Id<Movel>, movel: &Movel, chave: ChaveNivel, nome_do_ambiente: &str) {
        let projeto = self.projeto;
        let base = *id.uuid().as_bytes();
        let eixo = self.eixo_de(&movel.posicao);
        let colocacao_do_nivel = self.nivel(chave).colocacao;
        let colocacao = self.colocacao(Some(colocacao_do_nivel), eixo);
        let chapas: Vec<_> = projeto.chapas_do_movel(id).collect();
        let modo = self.perfil.moveis;

        // Em corpo único, os sólidos de todas as chapas são o corpo do próprio móvel.
        let mut solidos_do_corpo = Vec::new();
        let mut plates = Vec::new();
        let mut materiais_do_corpo: BTreeSet<Id<Material>> = BTreeSet::new();
        let mut escritas = 0usize;
        for (id_chapa, chapa) in &chapas {
            let (c, l, e) = (
                chapa.comprimento.mm(),
                chapa.largura.mm(),
                chapa.espessura.mm(),
            );
            if c <= MEDIDA_MINIMA_MM || l <= MEDIDA_MINIMA_MM || e <= MEDIDA_MINIMA_MM {
                self.aviso(
                    "IF007",
                    format!(
                        "{} / {}: medida zero; a chapa ficou de fora",
                        movel.nome,
                        chapa.nome_exibido()
                    ),
                );
                continue;
            }
            let estilo = self.material(chapa.material).and_then(|(_, estilo)| estilo);
            let perfil = self.perfil_retangulo(c / 2.0, l / 2.0, c, l);
            match modo {
                ModoMoveis::CorpoUnico => {
                    let posicao = self.eixo_de(&chapa.posicao);
                    let solido = self.extrusao(perfil, posicao, e);
                    self.pintar(solido, estilo);
                    solidos_do_corpo.push(solido);
                    materiais_do_corpo.insert(chapa.material);
                }
                ModoMoveis::Partes => {
                    let solido = self.extrusao(perfil, self.eixo_identidade, e);
                    self.pintar(solido, estilo);
                    let corpo = self.corpo(&[solido]);
                    let eixo_chapa = self.eixo_de(&chapa.posicao);
                    let colocacao_chapa = self.colocacao(Some(colocacao), eixo_chapa);
                    let base_chapa = *id_chapa.uuid().as_bytes();
                    let objeto = self.e.nova(format!(
                        "IFCPLATE('{}',{},{},$,$,{colocacao_chapa},{corpo},$,.SHEET.)",
                        guid_ifc(base_chapa),
                        self.dono,
                        rotulo(chapa.nome_exibido())
                    ));
                    self.usar_material(chapa.material, objeto);
                    let bordas: Vec<&str> = chapa
                        .fitas
                        .iter()
                        .filter(|(_, fita)| fita.is_some())
                        .map(|(borda, _)| match borda {
                            modelo::Borda::C1 => "C1",
                            modelo::Borda::C2 => "C2",
                            modelo::Borda::L1 => "L1",
                            modelo::Borda::L2 => "L2",
                        })
                        .collect();
                    self.pset(
                        base_chapa,
                        objeto,
                        "Axiordos",
                        vec![
                            ("Comprimento", Valor::Comprimento(c)),
                            ("Largura", Valor::Comprimento(l)),
                            ("Espessura", Valor::Comprimento(e)),
                            (
                                "Veio",
                                Valor::Rotulo(
                                    match chapa.veio {
                                        Veio::Comprimento => "comprimento",
                                        Veio::Largura => "largura",
                                        Veio::Indiferente => "indiferente",
                                    }
                                    .to_owned(),
                                ),
                            ),
                            ("BordasComFita", Valor::Rotulo(bordas.join(" "))),
                        ],
                    );
                    plates.push(objeto);
                }
            }
            escritas += 1;
            self.contagens.chapas += 1;
        }
        if escritas == 0 {
            self.aviso(
                "IF010",
                format!("{}: móvel sem chapas; foi escrito sem corpo", movel.nome),
            );
        }

        let representacao = if solidos_do_corpo.is_empty() {
            "$".to_owned()
        } else {
            self.corpo(&solidos_do_corpo).to_string()
        };
        let tag = if movel.numero > 0 {
            texto(&movel.numero.to_string())
        } else {
            "$".to_owned()
        };
        let objeto = self.e.nova(format!(
            "IFCFURNITURE('{}',{},{},$,$,{colocacao},{representacao},{tag},$)",
            guid_ifc(base),
            self.dono,
            rotulo(&movel.nome)
        ));
        self.nivel(chave).contidos.push(objeto);
        if !plates.is_empty() {
            self.e.nova(format!(
                "IFCRELAGGREGATES('{}',{},$,$,{objeto},({}))",
                guid_derivado(base, "partes"),
                self.dono,
                lista(&plates)
            ));
        }
        // Em corpo único o móvel leva os materiais das chapas (um conjunto de constituintes).
        if !materiais_do_corpo.is_empty() {
            let mut constituintes = Vec::new();
            for material in materiais_do_corpo {
                if let Some((objeto_do_material, _)) = self.material(material) {
                    let nome = self
                        .projeto
                        .obter(material)
                        .map_or_else(String::new, |m| m.nome.clone());
                    constituintes.push(self.e.nova(format!(
                        "IFCMATERIALCONSTITUENT({},$,{objeto_do_material},$,$)",
                        rotulo(&nome)
                    )));
                }
            }
            if !constituintes.is_empty() {
                let conjunto = self.e.nova(format!(
                    "IFCMATERIALCONSTITUENTSET($,$,({}))",
                    lista(&constituintes)
                ));
                self.e.nova(format!(
                    "IFCRELASSOCIATESMATERIAL('{}',{},$,$,({objeto}),{conjunto})",
                    guid_derivado(base, "material"),
                    self.dono
                ));
            }
        }
        self.pset(
            base,
            objeto,
            "Axiordos",
            vec![
                ("Numero", Valor::Inteiro(i64::from(movel.numero))),
                ("Ambiente", Valor::Rotulo(nome_do_ambiente.to_owned())),
                (
                    "Tipo",
                    Valor::Rotulo(
                        if movel.receita.is_some() {
                            "parametrico"
                        } else {
                            "livre"
                        }
                        .to_owned(),
                    ),
                ),
                (
                    "Chapas",
                    Valor::Inteiro(i64::try_from(escritas).unwrap_or(i64::MAX)),
                ),
            ],
        );
        self.contagens.moveis += 1;
    }
}
