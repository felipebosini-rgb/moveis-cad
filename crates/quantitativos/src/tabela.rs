//! Tabelas prontas para escrever: os quadros calculados, já arredondados e com os totais.
//!
//! É a ponte entre [`Quantitativos`] (em `f64`) e os formatos de saída (CSV e planilha
//! `.xlsx`): colunas na ordem e com os títulos do perfil, números como **inteiros em
//! unidades de 10^-casas** ([`arredondar_unidades`]) e, com `linhas_de_total`, as linhas de
//! subtotal e total, que somam esses mesmos inteiros (a soma que o leitor confere na planilha
//! bate com o total escrito, mesmo quando a soma dos arredondados difere do arredondado da
//! soma). Nenhum número passa por `format!("{:.2}")`: quem escreve formata a partir do inteiro.
//!
//! # Linhas de total (`linhas_de_total`)
//!
//! - Áreas: "Subtotal <nível>" depois das linhas de cada nível e "Total" no fim (somam área e
//!   perímetro; o pé-direito não se soma).
//! - Acabamentos: "Total" (soma áreas de piso e de forro, rodapé e as três colunas de parede;
//!   alturas não se somam).
//! - Paredes: "Subtotal <fase>" para cada fase que tem parede, na ordem existente, demolir,
//!   construir, depois de todas as linhas (as linhas são ordenadas por ambiente, não por
//!   fase); somam comprimento, áreas, volume e número de aberturas (altura e espessura não se
//!   somam). Não há "Total" geral: somaria paredes de fases incompatíveis (a demolir, a manter
//!   e a construir).
//! - Os outros quadros não têm linha de total.
//!
//! O rótulo ("Subtotal Térreo", "Total") vai na primeira coluna de texto do quadro no perfil;
//! as colunas que não se somam ficam vazias. Os textos "Total" e "Subtotal" são do perfil.

use modelo::Fase;

use crate::calculo::{Quantitativos, Unidade as UnidadeDeMedida, arredondar_unidades};
use crate::perfil::{Campo, ConfigNumeros, PerfilQuantitativos, Quadro};

/// Uma célula de tabela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Celula {
    Vazia,
    Texto(String),
    /// Número já arredondado: `unidades` em múltiplos de 10^-`casas` (123 com 2 casas = 1,23).
    Numero {
        unidades: i64,
        casas: u8,
    },
}

/// Uma linha de tabela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaTabela {
    pub celulas: Vec<Celula>,
    /// Linha de subtotal ou total (a planilha escreve em negrito).
    pub destaque: bool,
}

/// Um quadro pronto para escrever.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tabela {
    pub quadro: Quadro,
    /// Títulos das colunas, na ordem do perfil.
    pub titulos: Vec<String>,
    pub linhas: Vec<LinhaTabela>,
}

/// Casas decimais do campo conforme o perfil: área, comprimento (e medidas lineares), volume
/// ou contagem (0). `None` para campo de texto. `unidade` só vale para `Quantidade` da reforma.
pub(crate) fn casas_do_campo(
    campo: Campo,
    n: &ConfigNumeros,
    unidade: Option<UnidadeDeMedida>,
) -> Option<u8> {
    use Campo::*;
    match campo {
        Area | AreaPiso | ParedeBruta | VaosDescontados | ParedeLiquida | AreaForro | AreaBruta
        | AreaLiquida | AreaUnitaria | AreaTotal => Some(n.casas_area),
        Perimetro | PeDireito | Rodape | AlturaParede | AlturaForro | Comprimento | Altura
        | Espessura | Largura | Peitoril => Some(n.casas_comprimento),
        Volume => Some(n.casas_volume),
        QuantidadeComodos | NumeroAberturas => Some(0),
        Quantidade => Some(match unidade {
            Some(UnidadeDeMedida::M2) => n.casas_area,
            Some(UnidadeDeMedida::M3) => n.casas_volume,
            Some(UnidadeDeMedida::M) => n.casas_comprimento,
            Some(UnidadeDeMedida::Un) | None => 0,
        }),
        Nivel | Comodo | Ambiente | Piso | Forro | Tipo | Acabamento | Fase | Comodos | Parede
        | Codigo | Ambientes | Servico | Unidade | CodigoServico => None,
    }
}

/// Campos que as linhas de subtotal e total somam, por quadro.
pub(crate) fn campos_somados(quadro: Quadro) -> &'static [Campo] {
    use Campo::*;
    match quadro {
        Quadro::Areas => &[Area, Perimetro],
        Quadro::Acabamentos => &[
            AreaPiso,
            Rodape,
            ParedeBruta,
            VaosDescontados,
            ParedeLiquida,
            AreaForro,
        ],
        Quadro::Paredes => &[
            Comprimento,
            AreaBruta,
            VaosDescontados,
            AreaLiquida,
            Volume,
            NumeroAberturas,
        ],
        Quadro::ResumoAcabamentos | Quadro::Esquadrias | Quadro::Reforma => &[],
    }
}

fn texto(t: impl Into<String>) -> Celula {
    Celula::Texto(t.into())
}

fn numero(valor: f64, casas: u8) -> Celula {
    Celula::Numero {
        unidades: arredondar_unidades(valor, casas),
        casas,
    }
}

/// Célula de uma grandeza em `f64` (m, m², m³, contagem) do campo.
fn grandeza(
    campo: Campo,
    valor: f64,
    n: &ConfigNumeros,
    unidade: Option<UnidadeDeMedida>,
) -> Celula {
    match casas_do_campo(campo, n, unidade) {
        Some(casas) => numero(valor, casas),
        None => Celula::Vazia,
    }
}

fn contagem(valor: usize) -> Celula {
    Celula::Numero {
        unidades: i64::try_from(valor).unwrap_or(i64::MAX),
        casas: 0,
    }
}

/// Uma linha de dados antes de virar `LinhaTabela`: as células por campo e o agrupador dos
/// subtotais (nível nas áreas, fase nas paredes).
struct Bruta {
    celulas: Vec<Celula>,
    grupo: usize,
}

fn fase_ordem(fase: Fase) -> usize {
    match fase {
        Fase::Existente => 0,
        Fase::Demolir => 1,
        Fase::Construir => 2,
    }
}

const FASES: [Fase; 3] = [Fase::Existente, Fase::Demolir, Fase::Construir];

/// Constrói a tabela de um quadro. As colunas, a ordem e os títulos vêm do perfil; um campo que
/// o quadro não conhece (o perfil validado nunca tem) sai como coluna vazia.
pub fn tabela_do_quadro(q: &Quantitativos, perfil: &PerfilQuantitativos, quadro: Quadro) -> Tabela {
    let colunas = perfil.quadros.colunas(quadro);
    let n = &perfil.numeros;
    let t = &perfil.textos;

    // (célula do campo, grupo) por linha de dado.
    let brutas: Vec<Bruta> = match quadro {
        Quadro::Areas => q
            .areas
            .iter()
            .map(|l| Bruta {
                grupo: l.nivel_posicao,
                celulas: colunas
                    .iter()
                    .map(|c| match c.campo {
                        Campo::Nivel => texto(&l.nivel),
                        Campo::Comodo => texto(&l.comodo),
                        Campo::Ambiente => texto(&l.ambiente),
                        Campo::Area => grandeza(c.campo, l.area_m2, n, None),
                        Campo::Perimetro => grandeza(c.campo, l.perimetro_m, n, None),
                        Campo::PeDireito => grandeza(c.campo, l.pe_direito_m, n, None),
                        _ => Celula::Vazia,
                    })
                    .collect(),
            })
            .collect(),
        Quadro::Acabamentos => q
            .acabamentos
            .iter()
            .map(|l| Bruta {
                grupo: 0,
                celulas: colunas
                    .iter()
                    .map(|c| match c.campo {
                        Campo::Nivel => texto(&l.nivel),
                        Campo::Comodo => texto(&l.comodo),
                        Campo::Piso => texto(l.piso.join("; ")),
                        Campo::AreaPiso => grandeza(c.campo, l.area_piso_m2, n, None),
                        Campo::Rodape => grandeza(c.campo, l.rodape_m, n, None),
                        Campo::AlturaParede => grandeza(c.campo, l.altura_parede_m, n, None),
                        Campo::ParedeBruta => grandeza(c.campo, l.parede_bruta_m2, n, None),
                        Campo::VaosDescontados => grandeza(c.campo, l.vaos_descontados_m2, n, None),
                        Campo::ParedeLiquida => grandeza(c.campo, l.parede_liquida_m2, n, None),
                        Campo::Forro => texto(l.forro.join("; ")),
                        Campo::AreaForro => grandeza(c.campo, l.area_forro_m2, n, None),
                        Campo::AlturaForro => match l.altura_forro_m {
                            Some(h) => grandeza(c.campo, h, n, None),
                            None => Celula::Vazia,
                        },
                        _ => Celula::Vazia,
                    })
                    .collect(),
            })
            .collect(),
        Quadro::ResumoAcabamentos => q
            .resumo_acabamentos
            .iter()
            .map(|l| Bruta {
                grupo: 0,
                celulas: colunas
                    .iter()
                    .map(|c| match c.campo {
                        Campo::Tipo => texto(t.revestimento(l.tipo)),
                        Campo::Acabamento => texto(&l.acabamento),
                        Campo::Fase => texto(t.fase(l.fase)),
                        Campo::Area => grandeza(c.campo, l.area_m2, n, None),
                        Campo::QuantidadeComodos => contagem(l.quantidade_comodos),
                        Campo::Comodos => texto(l.comodos.join(", ")),
                        _ => Celula::Vazia,
                    })
                    .collect(),
            })
            .collect(),
        Quadro::Paredes => q
            .paredes
            .iter()
            .map(|l| Bruta {
                grupo: fase_ordem(l.fase),
                celulas: colunas
                    .iter()
                    .map(|c| match c.campo {
                        Campo::Ambiente => texto(&l.ambiente),
                        Campo::Parede => texto(&l.rotulo),
                        Campo::Fase => texto(t.fase(l.fase)),
                        Campo::Comprimento => grandeza(c.campo, l.comprimento_m, n, None),
                        Campo::Altura => grandeza(c.campo, l.altura_m, n, None),
                        Campo::Espessura => grandeza(c.campo, l.espessura_m, n, None),
                        Campo::AreaBruta => grandeza(c.campo, l.area_bruta_m2, n, None),
                        Campo::VaosDescontados => grandeza(c.campo, l.vaos_descontados_m2, n, None),
                        Campo::AreaLiquida => grandeza(c.campo, l.area_liquida_m2, n, None),
                        Campo::Volume => grandeza(c.campo, l.volume_m3, n, None),
                        Campo::NumeroAberturas => contagem(l.numero_aberturas),
                        _ => Celula::Vazia,
                    })
                    .collect(),
            })
            .collect(),
        Quadro::Esquadrias => q
            .esquadrias
            .iter()
            .map(|l| Bruta {
                grupo: 0,
                celulas: colunas
                    .iter()
                    .map(|c| match c.campo {
                        Campo::Codigo => texto(&l.codigo),
                        Campo::Tipo => texto(t.tipo_abertura(l.tipo)),
                        Campo::Largura => grandeza(c.campo, l.largura_m, n, None),
                        Campo::Altura => grandeza(c.campo, l.altura_m, n, None),
                        Campo::Peitoril => grandeza(c.campo, l.peitoril_m, n, None),
                        Campo::Fase => texto(t.fase(l.fase)),
                        Campo::Quantidade => contagem(l.quantidade),
                        Campo::AreaUnitaria => grandeza(c.campo, l.area_unitaria_m2, n, None),
                        Campo::AreaTotal => grandeza(c.campo, l.area_total_m2, n, None),
                        Campo::Comodos => texto(l.comodos.join(", ")),
                        Campo::Ambientes => texto(l.ambientes.join(", ")),
                        _ => Celula::Vazia,
                    })
                    .collect(),
            })
            .collect(),
        Quadro::Reforma => q
            .reforma
            .iter()
            .map(|l| Bruta {
                grupo: 0,
                celulas: colunas
                    .iter()
                    .map(|c| match c.campo {
                        Campo::Servico => texto(&l.servico),
                        Campo::CodigoServico => texto(&l.codigo),
                        Campo::Unidade => texto(l.unidade.texto()),
                        Campo::Quantidade => grandeza(c.campo, l.quantidade, n, Some(l.unidade)),
                        _ => Celula::Vazia,
                    })
                    .collect(),
            })
            .collect(),
    };

    let mut linhas: Vec<LinhaTabela> = Vec::with_capacity(brutas.len() + 4);
    let totais = if perfil.arquivo.linhas_de_total {
        let campos: Vec<Campo> = colunas.iter().map(|c| c.campo).collect();
        Totais::de(quadro, &campos, n)
    } else {
        None
    };
    let rotulo = |prefixo: &str, nome: Option<&str>| match nome {
        Some(nome) => format!("{prefixo} {nome}"),
        None => prefixo.to_owned(),
    };

    match (quadro, &totais) {
        (Quadro::Areas, Some(tot)) => {
            // Subtotal depois de cada nível (as linhas já vêm ordenadas por nível).
            let mut inicio = 0;
            while inicio < brutas.len() {
                let grupo = brutas[inicio].grupo;
                let fim = brutas[inicio..]
                    .iter()
                    .position(|b| b.grupo != grupo)
                    .map_or(brutas.len(), |p| inicio + p);
                for b in &brutas[inicio..fim] {
                    linhas.push(LinhaTabela {
                        celulas: b.celulas.clone(),
                        destaque: false,
                    });
                }
                let nome_do_nivel = &q.areas[inicio].nivel;
                linhas.push(tot.linha(
                    &rotulo(&t.subtotal, Some(nome_do_nivel)),
                    brutas[inicio..fim].iter().map(|b| &b.celulas),
                ));
                inicio = fim;
            }
            linhas.push(tot.linha(&t.total, brutas.iter().map(|b| &b.celulas)));
        }
        (Quadro::Paredes, Some(tot)) => {
            for b in &brutas {
                linhas.push(LinhaTabela {
                    celulas: b.celulas.clone(),
                    destaque: false,
                });
            }
            for fase in FASES {
                let da_fase: Vec<&Vec<Celula>> = brutas
                    .iter()
                    .filter(|b| b.grupo == fase_ordem(fase))
                    .map(|b| &b.celulas)
                    .collect();
                if !da_fase.is_empty() {
                    linhas.push(tot.linha(
                        &rotulo(&t.subtotal, Some(t.fase(fase))),
                        da_fase.into_iter(),
                    ));
                }
            }
        }
        (_, tot) => {
            for b in &brutas {
                linhas.push(LinhaTabela {
                    celulas: b.celulas.clone(),
                    destaque: false,
                });
            }
            if let Some(tot) = tot {
                linhas.push(tot.linha(&t.total, brutas.iter().map(|b| &b.celulas)));
            }
        }
    }

    Tabela {
        quadro,
        titulos: colunas.iter().map(|c| c.titulo.clone()).collect(),
        linhas,
    }
}

/// As seis tabelas, na ordem dos quadros, mesmo as desligadas em `saidas` (quem escreve
/// escolhe com [`SaidasLigadas::quadro_ligado`](crate::SaidasLigadas::quadro_ligado)).
pub fn tabelas(q: &Quantitativos, perfil: &PerfilQuantitativos) -> Vec<Tabela> {
    Quadro::TODOS
        .iter()
        .map(|quadro| tabela_do_quadro(q, perfil, *quadro))
        .collect()
}

/// O que uma coluna recebe nas linhas de subtotal e total.
#[derive(Clone, Copy)]
enum NoTotal {
    /// O rótulo ("Total", "Subtotal Térreo").
    Rotulo,
    /// A soma dos inteiros arredondados, com estas casas.
    Somar(u8),
    Vazia,
}

/// Como montar as linhas de subtotal e total de um quadro.
struct Totais {
    colunas: Vec<NoTotal>,
}

impl Totais {
    /// `None` se o quadro não tem linha de total. O rótulo vai na primeira coluna de texto.
    fn de(quadro: Quadro, campos: &[Campo], n: &ConfigNumeros) -> Option<Totais> {
        let somados = campos_somados(quadro);
        if somados.is_empty() {
            return None;
        }
        let mut rotulo_posto = false;
        let colunas = campos
            .iter()
            .map(|c| match casas_do_campo(*c, n, None) {
                None if !rotulo_posto => {
                    rotulo_posto = true;
                    NoTotal::Rotulo
                }
                Some(casas) if somados.contains(c) => NoTotal::Somar(casas),
                _ => NoTotal::Vazia,
            })
            .collect();
        Some(Totais { colunas })
    }

    /// Soma os inteiros arredondados das linhas, coluna a coluna.
    fn linha<'a>(
        &self,
        rotulo: &str,
        linhas: impl Iterator<Item = &'a Vec<Celula>>,
    ) -> LinhaTabela {
        let linhas: Vec<&Vec<Celula>> = linhas.collect();
        let celulas = self
            .colunas
            .iter()
            .enumerate()
            .map(|(i, coluna)| match coluna {
                NoTotal::Rotulo => Celula::Texto(rotulo.to_owned()),
                NoTotal::Vazia => Celula::Vazia,
                NoTotal::Somar(casas) => {
                    let mut soma: i64 = 0;
                    for l in &linhas {
                        if let Celula::Numero { unidades, .. } = l[i] {
                            soma = soma.saturating_add(unidades);
                        }
                    }
                    Celula::Numero {
                        unidades: soma,
                        casas: *casas,
                    }
                }
            })
            .collect();
        LinhaTabela {
            celulas,
            destaque: true,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::calculo::{LinhaArea, LinhaParede, calcular};
    use crate::csv::formatar_unidades;
    use crate::testes_comuns::perfil_exato;
    use modelo::Projeto;

    fn vazio() -> Quantitativos {
        calcular(&Projeto::novo("x"), &perfil_exato())
    }

    fn area(
        nivel_posicao: usize,
        nivel: &str,
        comodo: &str,
        area_m2: f64,
        perimetro_m: f64,
    ) -> LinhaArea {
        LinhaArea {
            nivel_posicao,
            nivel: nivel.to_owned(),
            comodo: comodo.to_owned(),
            ambiente: String::new(),
            area_m2,
            perimetro_m,
            pe_direito_m: 2.7,
        }
    }

    fn parede(fase: Fase, comprimento_m: f64) -> LinhaParede {
        LinhaParede {
            ambiente: "Estar".to_owned(),
            rotulo: "Parede 1".to_owned(),
            fase,
            comprimento_m,
            altura_m: 2.7,
            espessura_m: 0.15,
            area_bruta_m2: comprimento_m * 2.7,
            vaos_descontados_m2: 0.0,
            area_liquida_m2: comprimento_m * 2.7,
            volume_m3: 0.014,
            numero_aberturas: 1,
        }
    }

    /// Texto das células de uma linha, números formatados com vírgula.
    fn textos(l: &LinhaTabela) -> Vec<String> {
        l.celulas
            .iter()
            .map(|c| match c {
                Celula::Vazia => String::new(),
                Celula::Texto(t) => t.clone(),
                Celula::Numero { unidades, casas } => formatar_unidades(*unidades, *casas, ','),
            })
            .collect()
    }

    #[test]
    fn total_soma_os_arredondados_e_nao_arredonda_a_soma() {
        let mut q = vazio();
        // 0,014 arredonda para 0,01 em cada linha; a soma exata, 0,042, arredondaria para
        // 0,04, mas a soma dos arredondados (o que o leitor confere) é 0,03.
        for c in ["A", "B", "C"] {
            q.areas.push(area(0, "Térreo", c, 0.014, 0.014));
        }
        let t = tabela_do_quadro(&q, &perfil_exato(), Quadro::Areas);
        let linhas: Vec<Vec<String>> = t.linhas.iter().map(textos).collect();
        assert_eq!(linhas[0], ["Térreo", "A", "", "0,01", "0,01", "2,70"]);
        assert_eq!(linhas[3], ["Subtotal Térreo", "", "", "0,03", "0,03", ""]);
        assert_eq!(linhas[4], ["Total", "", "", "0,03", "0,03", ""]);
        assert!(t.linhas[3].destaque && t.linhas[4].destaque && !t.linhas[0].destaque);
    }

    #[test]
    fn subtotal_por_nivel_e_total_geral() {
        let mut q = vazio();
        q.areas.push(area(0, "Térreo", "Sala", 12.0, 14.0));
        q.areas.push(area(0, "Térreo", "Cozinha", 8.5, 12.0));
        q.areas.push(area(1, "Superior", "Quarto", 10.0, 13.0));
        let t = tabela_do_quadro(&q, &perfil_exato(), Quadro::Areas);
        let rotulos: Vec<String> = t.linhas.iter().map(|l| textos(l)[0].clone()).collect();
        assert_eq!(
            rotulos,
            [
                "Térreo",
                "Térreo",
                "Subtotal Térreo",
                "Superior",
                "Subtotal Superior",
                "Total"
            ]
        );
        assert_eq!(textos(&t.linhas[2])[3], "20,50");
        assert_eq!(textos(&t.linhas[4])[3], "10,00");
        assert_eq!(textos(&t.linhas[5])[3], "30,50");
        assert_eq!(textos(&t.linhas[5])[4], "39,00");
    }

    #[test]
    fn sem_linhas_de_total_nao_ha_subtotal() {
        let mut q = vazio();
        q.areas.push(area(0, "Térreo", "Sala", 12.0, 14.0));
        let mut perfil = perfil_exato();
        perfil.arquivo.linhas_de_total = false;
        let t = tabela_do_quadro(&q, &perfil, Quadro::Areas);
        assert_eq!(t.linhas.len(), 1);
    }

    #[test]
    fn total_de_projeto_vazio_tem_zeros_com_as_casas_do_perfil() {
        let t = tabela_do_quadro(&vazio(), &perfil_exato(), Quadro::Areas);
        assert_eq!(t.linhas.len(), 1);
        assert_eq!(textos(&t.linhas[0]), ["Total", "", "", "0,00", "0,00", ""]);
        // Paredes não têm "Total" geral, e sem parede não há subtotal de fase.
        let t = tabela_do_quadro(&vazio(), &perfil_exato(), Quadro::Paredes);
        assert!(t.linhas.is_empty());
    }

    #[test]
    fn paredes_tem_subtotal_por_fase_depois_das_linhas() {
        let mut q = vazio();
        q.paredes.push(parede(Fase::Construir, 1.014));
        q.paredes.push(parede(Fase::Existente, 2.0));
        q.paredes.push(parede(Fase::Construir, 1.014));
        let t = tabela_do_quadro(&q, &perfil_exato(), Quadro::Paredes);
        let fases: Vec<String> = t.linhas.iter().map(|l| textos(l)[0].clone()).collect();
        // Ordem das paredes é a do cálculo; os subtotais vêm depois, existente antes de
        // construir, e só das fases que têm parede.
        assert_eq!(
            fases,
            [
                "Estar",
                "Estar",
                "Estar",
                "Subtotal Existente",
                "Subtotal Construir"
            ]
        );
        // Comprimento: 1,014 arredonda para 1,01 (duas vezes) e 2,00.
        assert_eq!(textos(&t.linhas[3])[3], "2,00");
        assert_eq!(textos(&t.linhas[4])[3], "2,02");
        // Volume (3 casas) e número de aberturas (contagem) também somam.
        assert_eq!(textos(&t.linhas[4])[9], "0,028");
        assert_eq!(textos(&t.linhas[4])[10], "2");
        // Altura e espessura não se somam.
        assert_eq!(textos(&t.linhas[4])[4], "");
        assert_eq!(textos(&t.linhas[4])[5], "");
        // Sem "Total" geral: somaria fases incompatíveis.
        assert!(t.linhas.iter().all(|l| textos(l)[0] != "Total"));
    }

    #[test]
    fn rotulo_vai_na_primeira_coluna_de_texto_do_perfil() {
        let mut q = vazio();
        q.areas.push(area(0, "Térreo", "Sala", 12.0, 14.0));
        let mut perfil = perfil_exato();
        // Área primeiro, depois Cômodo: o rótulo cai na coluna do cômodo.
        perfil
            .quadros
            .areas
            .colunas
            .retain(|c| matches!(c.campo, Campo::Area | Campo::Comodo));
        perfil
            .quadros
            .areas
            .colunas
            .sort_by_key(|c| c.campo != Campo::Area);
        let t = tabela_do_quadro(&q, &perfil, Quadro::Areas);
        assert_eq!(t.titulos, ["Área (m²)", "Cômodo"]);
        assert_eq!(textos(&t.linhas[2]), ["12,00", "Total"]);
    }

    #[test]
    fn campo_de_outro_quadro_sai_vazio_sem_panico() {
        // Perfil não validado com campo de outro quadro: coluna vazia, sem pânico.
        let mut q = vazio();
        q.areas.push(area(0, "Térreo", "Sala", 12.0, 14.0));
        let mut perfil = perfil_exato();
        perfil.quadros.areas.colunas[0].campo = Campo::Codigo;
        let t = tabela_do_quadro(&q, &perfil, Quadro::Areas);
        assert_eq!(t.linhas[0].celulas[0], Celula::Vazia);
    }

    #[test]
    fn quantidade_da_reforma_usa_as_casas_da_unidade() {
        let t = tabela_do_quadro(&vazio(), &perfil_exato(), Quadro::Reforma);
        let por_servico: Vec<(String, String, String)> = t
            .linhas
            .iter()
            .map(|l| {
                let c = textos(l);
                (c[0].clone(), c[1].clone(), c[2].clone())
            })
            .collect();
        assert!(por_servico.iter().all(|(_, u, q)| match u.as_str() {
            "m²" | "m" => q == "0,00",
            "m³" => q == "0,000",
            _ => q == "0",
        }));
        assert!(por_servico.iter().any(|(_, u, _)| u == "m³"));
        assert!(por_servico.iter().any(|(_, u, _)| u == "un"));
        // Reforma não tem linha de total.
        assert!(t.linhas.iter().all(|l| !l.destaque));
    }
}
