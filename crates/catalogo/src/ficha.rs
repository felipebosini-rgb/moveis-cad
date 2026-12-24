//! A ficha técnica de uma ferragem: as medidas da regra de furação, como um fabricante as
//! escreve, e a conferência ("conferida em DD/MM/AAAA por X").
//!
//! Sem janela e sem disco. A tela do catálogo mostra estas linhas para a pessoa comparar com a
//! ficha do fabricante. As medidas vêm da mesma regra que a furação usa, mas nem toda linha sai
//! na peça: onde o programa não usa um campo, a linha diz isso no próprio valor. São três avisos:
//! "(não usado pelo programa)" no passo da corrediça; "(não muda a furação)" no comprimento da
//! cavilha; e "(não usada nesta fixação)" (ou "(não usado nesta fixação)", para o lado de
//! referência) quando a fixação da ferragem de canto não usa aquele campo: a referência do lado e
//! a altura do primeiro furo mudam de uso conforme a fixação (base e tampo, ou lateral da abertura).
//!
//! Cada struct de regra é desestruturada **sem `..`**: campo novo na regra não compila enquanto
//! não aparecer aqui.

use modelo::{
    Conferencia, FixacaoDeCanto, FixacaoTrilho, ItemFerragem, LadoDeReferencia, Medida,
    ProfundidadeTambor, ReferenciaDeProfundidade, RegraCavilha, RegraCorredicaTelescopica,
    RegraDobradicaCaneco, RegraDobradicaDeLigacao, RegraFerragemDeCanto, RegraFuracao,
    RegraMinifix, RegraParafusoMontagem, RegraPistao, RegraPuxador, RegraSuporteCabideiro,
    RegraSuportePrateleira, RegraTrilho, RegraTuboCabideiro, TabelaQuantidade, TipoFerragemDeCanto,
};

use crate::empresa::texto_dos_codigos_externos;

/// Uma linha da ficha: o nome de ficha técnica e o valor pronto para ler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MedidaDaFicha {
    pub nome: String,
    pub valor: String,
}

/// Se a regra fura alguma peça. Não furam a ferragem sem usinagem (o kit de roldanas) e o tubo do
/// cabideiro (só une as chapas): essas não têm ficha de furação a conferir. Sem `_`: regra nova
/// não compila até ser classificada aqui.
pub fn fura(regra: &RegraFuracao) -> bool {
    match regra {
        RegraFuracao::Minifix(_)
        | RegraFuracao::Cavilha(_)
        | RegraFuracao::ParafusoMontagem(_)
        | RegraFuracao::DobradicaCaneco(_)
        | RegraFuracao::CorredicaTelescopica(_)
        | RegraFuracao::SuportePrateleira(_)
        | RegraFuracao::Puxador(_)
        | RegraFuracao::Pistao(_)
        | RegraFuracao::Trilho(_)
        | RegraFuracao::DobradicaDeLigacao(_)
        | RegraFuracao::FerragemDeCanto(_)
        | RegraFuracao::SuporteCabideiro(_) => true,
        RegraFuracao::TuboCabideiro(_) | RegraFuracao::SemUsinagem => false,
    }
}

/// Limite de caracteres de quem conferiu.
const MAXIMO_DE_CARACTERES_DO_CONFERENTE: usize = 80;

/// As medidas da regra, uma linha por medida (e por faixa de tabela), na ordem dos campos.
///
/// A medida sai com toda a precisão que a regra guarda, com vírgula decimal: 12,75 mm continua
/// 12,75 mm (a tela não arredonda, para a pessoa não conferir um número que não é o da peça).
/// Booleano: "sim" ou "não". Enum: a palavra legível. Tabela: uma linha por faixa.
pub fn medidas_da_regra(regra: &RegraFuracao) -> Vec<MedidaDaFicha> {
    let mut v = Vec::new();
    match regra {
        RegraFuracao::Minifix(r) => {
            let RegraMinifix {
                diametro_tambor,
                distancia_centro_borda,
                profundidade_tambor,
                diametro_haste,
                profundidade_haste,
                diametro_pino,
                profundidade_pino,
                quantidade,
                distancia_extremas,
            } = r;
            mm(&mut v, "Diâmetro do tambor", *diametro_tambor);
            mm(
                &mut v,
                "Centro do tambor até a borda",
                *distancia_centro_borda,
            );
            for p in profundidade_tambor {
                profundidade_do_tambor(&mut v, p);
            }
            mm(&mut v, "Diâmetro do furo da haste", *diametro_haste);
            mm(&mut v, "Profundidade do furo da haste", *profundidade_haste);
            mm(&mut v, "Diâmetro do furo do pino", *diametro_pino);
            mm(&mut v, "Profundidade do furo do pino", *profundidade_pino);
            faixas(
                &mut v,
                sujeito_da_quantidade(regra).expect("a regra com tabela de quantidade tem sujeito"),
                quantidade,
            );
            mm(
                &mut v,
                "Primeiro e último minifix até a ponta da junção",
                *distancia_extremas,
            );
        }
        RegraFuracao::Cavilha(r) => {
            let RegraCavilha {
                diametro,
                comprimento,
                profundidade_borda,
                profundidade_face,
                distancia_do_minifix,
            } = r;
            mm(&mut v, "Diâmetro do furo da cavilha", *diametro);
            mm_sem_uso(
                &mut v,
                "Comprimento da cavilha",
                *comprimento,
                "não muda a furação",
            );
            mm(&mut v, "Profundidade do furo na borda", *profundidade_borda);
            mm(&mut v, "Profundidade do furo na face", *profundidade_face);
            mm(&mut v, "Distância até o minifix", *distancia_do_minifix);
        }
        RegraFuracao::ParafusoMontagem(r) => {
            let RegraParafusoMontagem {
                diametro_passante,
                escareado,
                diametro_guia,
                profundidade_guia,
            } = r;
            mm(&mut v, "Diâmetro do furo passante", *diametro_passante);
            sim_nao(&mut v, "Escareado", *escareado);
            mm(&mut v, "Diâmetro do furo guia", *diametro_guia);
            mm(&mut v, "Profundidade do furo guia", *profundidade_guia);
        }
        RegraFuracao::DobradicaCaneco(r) => {
            let RegraDobradicaCaneco {
                diametro_caneco,
                profundidade_caneco,
                distancia_caneco_borda,
                diametro_furo_calco,
                profundidade_furo_calco,
                distancia_calco_borda,
                distancia_entre_furos_calco,
                sobreposicao,
                quantidade,
                distancia_extremas,
            } = r;
            mm(&mut v, "Diâmetro do caneco", *diametro_caneco);
            mm(&mut v, "Profundidade do caneco", *profundidade_caneco);
            mm(
                &mut v,
                "Centro do caneco até a borda da porta",
                *distancia_caneco_borda,
            );
            mm(&mut v, "Diâmetro do furo do calço", *diametro_furo_calco);
            mm(
                &mut v,
                "Profundidade do furo do calço",
                *profundidade_furo_calco,
            );
            mm(
                &mut v,
                "Linha dos furos do calço até a face interna da porta",
                *distancia_calco_borda,
            );
            mm(
                &mut v,
                "Distância entre os 2 furos do calço",
                *distancia_entre_furos_calco,
            );
            palavra(
                &mut v,
                "Sobreposição",
                match sobreposicao {
                    modelo::Sobreposicao::Total => "total",
                    modelo::Sobreposicao::Meia => "meia",
                    modelo::Sobreposicao::Embutida => "embutida",
                },
            );
            faixas(
                &mut v,
                sujeito_da_quantidade(regra).expect("a regra com tabela de quantidade tem sujeito"),
                quantidade,
            );
            mm(
                &mut v,
                "Distância das dobradiças extremas até a ponta",
                *distancia_extremas,
            );
        }
        RegraFuracao::CorredicaTelescopica(r) => {
            let RegraCorredicaTelescopica {
                folga_lateral,
                diametro_furo,
                profundidade_furo,
                distancia_linha_furos,
                altura_linha_furos,
                passo,
                distancia_entre_furos,
                comprimento_minimo,
                comprimento_maximo,
                incremento,
                folga_traseira,
            } = r;
            mm(&mut v, "Folga lateral", *folga_lateral);
            mm(&mut v, "Diâmetro do furo", *diametro_furo);
            mm(&mut v, "Profundidade do furo", *profundidade_furo);
            mm(
                &mut v,
                "Centro do primeiro furo até a frente da lateral da gaveta",
                *distancia_linha_furos,
            );
            mm(
                &mut v,
                "Altura da linha de furos acima da borda de baixo da lateral da gaveta",
                *altura_linha_furos,
            );
            // O motor não lê este passo (a corrediça usa a distância entre os furos): a linha
            // avisa, para a pessoa não conferir um valor que não vai para a peça.
            mm_sem_uso(
                &mut v,
                "Passo da furação da lateral",
                *passo,
                "não usado pelo programa",
            );
            mm(
                &mut v,
                "Distância entre os furos usados ao longo da corrediça",
                *distancia_entre_furos,
            );
            mm(&mut v, "Comprimento mínimo", *comprimento_minimo);
            mm(&mut v, "Comprimento máximo", *comprimento_maximo);
            mm(&mut v, "Incremento do comprimento", *incremento);
            mm(&mut v, "Folga traseira", *folga_traseira);
        }
        RegraFuracao::SuportePrateleira(r) => {
            let RegraSuportePrateleira {
                diametro,
                profundidade,
                distancia_frente,
                distancia_fundo,
                passo,
                furos_acima,
                furos_abaixo,
                queda,
            } = r;
            mm(&mut v, "Diâmetro do furo", *diametro);
            mm(&mut v, "Profundidade do furo", *profundidade);
            mm(
                &mut v,
                "Coluna da frente até a frente da lateral",
                *distancia_frente,
            );
            mm(
                &mut v,
                "Coluna do fundo até a borda de trás da prateleira",
                *distancia_fundo,
            );
            mm(&mut v, "Passo dos furos", *passo);
            numero(&mut v, "Furos acima da posição da prateleira", *furos_acima);
            numero(
                &mut v,
                "Furos abaixo da posição da prateleira",
                *furos_abaixo,
            );
            mm(
                &mut v,
                "Queda do furo abaixo da face de baixo da prateleira",
                *queda,
            );
        }
        RegraFuracao::Puxador(r) => {
            let RegraPuxador {
                diametro,
                entre_furos,
            } = r;
            mm(&mut v, "Diâmetro do furo", *diametro);
            // Zero = puxador de um furo só (ver `RegraPuxador::entre_furos`): sem distância a medir.
            if *entre_furos == Medida::ZERO {
                palavra(&mut v, "Distância entre os furos", "um furo só");
            } else {
                mm(&mut v, "Distância entre os furos", *entre_furos);
            }
        }
        RegraFuracao::Pistao(r) => {
            let RegraPistao {
                diametro_furo,
                profundidade_furo_lateral,
                profundidade_furo_frente,
                distancia_entre_furos,
                distancia_lateral_frente,
                distancia_frente_borda,
                distancia_topo_lateral,
                distancia_topo_frente,
            } = r;
            mm(&mut v, "Diâmetro do furo", *diametro_furo);
            mm(
                &mut v,
                "Profundidade do furo na lateral",
                *profundidade_furo_lateral,
            );
            mm(
                &mut v,
                "Profundidade do furo na frente",
                *profundidade_furo_frente,
            );
            mm(&mut v, "Distância entre os 2 furos", *distancia_entre_furos);
            mm(
                &mut v,
                "Lateral: centro da fixação até a face interna da frente",
                *distancia_lateral_frente,
            );
            mm(
                &mut v,
                "Frente: centro da fixação até a borda lateral",
                *distancia_frente_borda,
            );
            mm(
                &mut v,
                "Lateral: centro da fixação até a borda de cima da frente",
                *distancia_topo_lateral,
            );
            mm(
                &mut v,
                "Frente: centro da fixação até a borda de cima",
                *distancia_topo_frente,
            );
        }
        RegraFuracao::Trilho(r) => {
            let RegraTrilho {
                planos,
                distancia_entre_planos,
                largura,
                recuo_frontal,
                desconto_altura,
                fixacao,
                comprimento_desconto,
            } = r;
            numero(&mut v, "Planos de correr", *planos);
            mm(&mut v, "Distância entre os planos", *distancia_entre_planos);
            mm(&mut v, "Largura do trilho", *largura);
            mm(
                &mut v,
                "Recuo da frente até o começo do trilho",
                *recuo_frontal,
            );
            mm(&mut v, "Desconto da altura da folha", *desconto_altura);
            match fixacao {
                FixacaoTrilho::Parafusos {
                    diametro,
                    profundidade,
                    distancia_pontas,
                    espacamento_maximo,
                } => {
                    palavra(&mut v, "Fixação", "parafusos");
                    mm(&mut v, "Diâmetro do furo da fixação", *diametro);
                    mm(&mut v, "Profundidade do furo da fixação", *profundidade);
                    mm(
                        &mut v,
                        "Centro do furo até a ponta do trilho",
                        *distancia_pontas,
                    );
                    mm(
                        &mut v,
                        "Espaçamento máximo entre os furos",
                        *espacamento_maximo,
                    );
                }
                FixacaoTrilho::Canal {
                    largura,
                    profundidade,
                } => {
                    palavra(&mut v, "Fixação", "canal");
                    mm(&mut v, "Largura do canal", *largura);
                    mm(&mut v, "Profundidade do canal", *profundidade);
                }
            }
            mm(
                &mut v,
                "Desconto do comprimento do trilho",
                *comprimento_desconto,
            );
        }
        RegraFuracao::TuboCabideiro(r) => {
            let RegraTuboCabideiro {
                comprimento_desconto,
                distancia_topo,
                largura_secao,
                altura_secao,
                largura_maxima_sem_apoio,
                profundidade_minima,
                altura_minima_livre,
            } = r;
            mm(
                &mut v,
                "Desconto do comprimento do tubo",
                *comprimento_desconto,
            );
            mm(
                &mut v,
                "Eixo do tubo até a face de baixo da peça de cima",
                *distancia_topo,
            );
            mm(&mut v, "Largura da seção do tubo", *largura_secao);
            mm(&mut v, "Altura da seção do tubo", *altura_secao);
            mm(
                &mut v,
                "Largura livre a partir da qual o tubo pode flechar",
                *largura_maxima_sem_apoio,
            );
            mm(
                &mut v,
                "Profundidade livre mínima do vão",
                *profundidade_minima,
            );
            mm(&mut v, "Altura livre mínima do vão", *altura_minima_livre);
        }
        RegraFuracao::SuporteCabideiro(r) => {
            let RegraSuporteCabideiro {
                furos,
                diametro_furo,
                profundidade_furo,
                distancia_entre_furos,
            } = r;
            numero(&mut v, "Furos do suporte", *furos);
            mm(&mut v, "Diâmetro do furo", *diametro_furo);
            mm(&mut v, "Profundidade do furo", *profundidade_furo);
            mm(&mut v, "Distância entre os furos", *distancia_entre_furos);
        }
        RegraFuracao::DobradicaDeLigacao(r) => {
            let RegraDobradicaDeLigacao {
                diametro_caneco,
                profundidade_caneco,
                distancia_caneco_borda,
                diametro_furo_base,
                profundidade_furo_base,
                distancia_base_borda,
                distancia_entre_furos_base,
                quantidade,
                distancia_extremas,
            } = r;
            mm(&mut v, "Diâmetro do caneco", *diametro_caneco);
            mm(&mut v, "Profundidade do caneco", *profundidade_caneco);
            mm(
                &mut v,
                "Centro do caneco até a borda que encontra a outra folha",
                *distancia_caneco_borda,
            );
            mm(&mut v, "Diâmetro do furo da base", *diametro_furo_base);
            mm(
                &mut v,
                "Profundidade do furo da base",
                *profundidade_furo_base,
            );
            mm(
                &mut v,
                "Centro dos furos da base até a borda do lado do canto (folha que recebe a base)",
                *distancia_base_borda,
            );
            mm(
                &mut v,
                "Distância entre os 2 furos da base",
                *distancia_entre_furos_base,
            );
            faixas(
                &mut v,
                sujeito_da_quantidade(regra).expect("a regra com tabela de quantidade tem sujeito"),
                quantidade,
            );
            mm(
                &mut v,
                "Distância das dobradiças extremas até a ponta",
                *distancia_extremas,
            );
        }
        RegraFuracao::FerragemDeCanto(r) => {
            let RegraFerragemDeCanto {
                tipo,
                largura_minima,
                profundidade_minima,
                altura_minima,
                fixacao,
                furos,
                diametro_furo,
                profundidade_furo,
                distancia_lado,
                lado,
                distancia_profundidade,
                profundidade,
                distancia_entre_furos,
                altura_primeiro_furo,
            } = r;
            palavra(
                &mut v,
                "Tipo",
                match tipo {
                    TipoFerragemDeCanto::Carrossel => "carrossel",
                    TipoFerragemDeCanto::MeiaLua => "meia-lua",
                    TipoFerragemDeCanto::CantoMagico => "canto mágico",
                },
            );
            mm(&mut v, "Largura mínima do vão", *largura_minima);
            mm(&mut v, "Profundidade mínima do vão", *profundidade_minima);
            mm(&mut v, "Altura mínima do vão", *altura_minima);
            palavra(
                &mut v,
                "Fixação",
                match fixacao {
                    FixacaoDeCanto::BaseETampo => "base e tampo",
                    FixacaoDeCanto::LateralDaAbertura => "lateral da abertura",
                },
            );
            numero(&mut v, "Furos em cada linha", *furos);
            mm(&mut v, "Diâmetro do furo", *diametro_furo);
            mm(&mut v, "Profundidade do furo", *profundidade_furo);
            // Só a fixação de base e tampo usa a referência do lado: com a lateral da abertura, a
            // linha avisa que o lado de referência não entra na furação.
            let usa_o_lado = matches!(fixacao, FixacaoDeCanto::BaseETampo);
            let nome_do_lado = "Distância do lado de referência até o meio da linha de furos";
            if usa_o_lado {
                mm(&mut v, nome_do_lado, *distancia_lado);
            } else {
                mm_sem_uso(
                    &mut v,
                    nome_do_lado,
                    *distancia_lado,
                    "não usada nesta fixação",
                );
            }
            let texto_do_lado = match lado {
                LadoDeReferencia::Canto => "canto",
                LadoDeReferencia::Abertura => "abertura",
            };
            if usa_o_lado {
                palavra(&mut v, "Lado de referência", texto_do_lado);
            } else {
                palavra_sem_uso(
                    &mut v,
                    "Lado de referência",
                    texto_do_lado,
                    "não usado nesta fixação",
                );
            }
            mm(
                &mut v,
                "Distância da profundidade de referência até a linha de furos",
                *distancia_profundidade,
            );
            palavra(
                &mut v,
                "Profundidade medida a partir da",
                match profundidade {
                    ReferenciaDeProfundidade::Frente => "frente",
                    ReferenciaDeProfundidade::Fundo => "fundo",
                },
            );
            mm(&mut v, "Distância entre os furos", *distancia_entre_furos);
            // Só a lateral da abertura usa esta altura: com base e tampo, a linha avisa.
            let nao_usada = matches!(fixacao, FixacaoDeCanto::BaseETampo);
            let nome = "Altura do primeiro furo a partir da face de baixo do vão";
            if nao_usada {
                mm_sem_uso(
                    &mut v,
                    nome,
                    *altura_primeiro_furo,
                    "não usada nesta fixação",
                );
            } else {
                mm(&mut v, nome, *altura_primeiro_furo);
            }
        }
        RegraFuracao::SemUsinagem => {}
    }
    v
}

/// Uma linha de medida, com toda a precisão.
fn mm(v: &mut Vec<MedidaDaFicha>, nome: &str, m: Medida) {
    v.push(MedidaDaFicha {
        nome: nome.to_owned(),
        valor: texto_mm(m),
    });
}

/// Uma linha de medida que o programa não usa: o valor vem seguido do aviso entre parênteses.
fn mm_sem_uso(v: &mut Vec<MedidaDaFicha>, nome: &str, m: Medida, aviso: &str) {
    v.push(MedidaDaFicha {
        nome: nome.to_owned(),
        valor: format!("{} ({aviso})", texto_mm(m)),
    });
}

/// Uma linha de palavra que o programa não usa: a palavra vem seguida do aviso entre parênteses.
fn palavra_sem_uso(v: &mut Vec<MedidaDaFicha>, nome: &str, texto: &str, aviso: &str) {
    v.push(MedidaDaFicha {
        nome: nome.to_owned(),
        valor: format!("{texto} ({aviso})"),
    });
}

/// Uma linha de número inteiro (furos, planos).
fn numero(v: &mut Vec<MedidaDaFicha>, nome: &str, n: impl std::fmt::Display) {
    v.push(MedidaDaFicha {
        nome: nome.to_owned(),
        valor: n.to_string(),
    });
}

/// Uma linha de sim ou não.
fn sim_nao(v: &mut Vec<MedidaDaFicha>, nome: &str, b: bool) {
    palavra(v, nome, if b { "sim" } else { "não" });
}

/// Uma linha de palavra (enum, fixação).
fn palavra(v: &mut Vec<MedidaDaFicha>, nome: &str, texto: &str) {
    v.push(MedidaDaFicha {
        nome: nome.to_owned(),
        valor: texto.to_owned(),
    });
}

/// Uma medida com a unidade e a vírgula decimal. Sem arredondar: 12,75 mm sai 12,75 mm.
fn texto_mm(m: Medida) -> String {
    format!("{} mm", m.mm()).replace('.', ",")
}

/// A linha de profundidade do tambor do minifix, para a espessura de chapa a partir da qual vale.
fn profundidade_do_tambor(v: &mut Vec<MedidaDaFicha>, p: &ProfundidadeTambor) {
    let ProfundidadeTambor {
        espessura_minima,
        profundidade,
    } = p;
    v.push(MedidaDaFicha {
        nome: format!(
            "Profundidade do tambor, chapa a partir de {}",
            texto_mm(*espessura_minima)
        ),
        valor: texto_mm(*profundidade),
    });
}

/// Pelo quê a tabela de quantidade da regra varia, com as palavras que a ficha usa. `None` para as
/// regras sem tabela de quantidade. Sem `_`: regra nova não compila até ser classificada aqui.
pub fn sujeito_da_quantidade(regra: &RegraFuracao) -> Option<&'static str> {
    match regra {
        RegraFuracao::Minifix(_) => Some("profundidade da junção"),
        RegraFuracao::DobradicaCaneco(_) => Some("altura da porta"),
        RegraFuracao::DobradicaDeLigacao(_) => Some("altura da folha"),
        RegraFuracao::Cavilha(_)
        | RegraFuracao::ParafusoMontagem(_)
        | RegraFuracao::CorredicaTelescopica(_)
        | RegraFuracao::SuportePrateleira(_)
        | RegraFuracao::Puxador(_)
        | RegraFuracao::Pistao(_)
        | RegraFuracao::Trilho(_)
        | RegraFuracao::FerragemDeCanto(_)
        | RegraFuracao::TuboCabideiro(_)
        | RegraFuracao::SuporteCabideiro(_)
        | RegraFuracao::SemUsinagem => None,
    }
}

/// As faixas de uma tabela de quantidade, uma linha por faixa. `sujeito` diz pelo quê a
/// quantidade varia ("junção", "porta", "folha").
fn faixas(v: &mut Vec<MedidaDaFicha>, sujeito: &str, tabela: &TabelaQuantidade) {
    let faixas = &tabela.0;
    if let [unica] = faixas.as_slice()
        && unica.ate.is_none()
    {
        palavra_quantidade(
            v,
            format!("Quantidade, qualquer {sujeito}"),
            unica.quantidade,
        );
        return;
    }
    let mut anterior: Option<Medida> = None;
    for f in faixas {
        let nome = match (f.ate, anterior) {
            (Some(ate), None) => format!("Quantidade, {sujeito} até {}", texto_mm(ate)),
            (Some(ate), Some(antes)) => format!(
                "Quantidade, {sujeito} acima de {} até {}",
                texto_mm(antes),
                texto_mm(ate)
            ),
            (None, Some(antes)) => {
                format!("Quantidade, {sujeito} acima de {}", texto_mm(antes))
            }
            // Só a última faixa pode ser aberta, e a validação exige que ela seja a única aberta
            // (com as outras antes): sem faixa anterior aqui, a única já saiu acima.
            (None, None) => format!("Quantidade, qualquer {sujeito}"),
        };
        palavra_quantidade(v, nome, f.quantidade);
        anterior = f.ate.or(anterior);
    }
}

fn palavra_quantidade(v: &mut Vec<MedidaDaFicha>, nome: String, quantidade: u8) {
    v.push(MedidaDaFicha {
        nome,
        valor: quantidade.to_string(),
    });
}

/// Uma linha que muda de um item para outro. `None` do lado em que a linha não existe (faixa de
/// tabela que entrou ou saiu da regra).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MudancaDaFicha {
    pub nome: String,
    pub antes: Option<String>,
    pub depois: Option<String>,
}

/// O que muda de um item de ferragem para outro, como a tela o mostra. Primeiro os campos fora da
/// regra que diferem (nome, tipo, unidade, peças por unidade, códigos em outros sistemas e forma no
/// desenho 3D), depois as medidas da regra, casadas pelo nome. Código, revisão e conferência não
/// entram: não são o que a ficha técnica mostra.
pub fn mudancas_do_item(antes: &ItemFerragem, depois: &ItemFerragem) -> Vec<MudancaDaFicha> {
    // Sem `..`: campo novo no item não compila enquanto não passar por aqui.
    let ItemFerragem {
        nome: nome_antes,
        codigo: _,
        revisao: _,
        tipo: tipo_antes,
        unidade: unidade_antes,
        pecas_por_unidade: pecas_antes,
        codigos_externos: codigos_antes,
        regra: regra_antes,
        conferido_em: _,
        forma: forma_antes,
    } = antes;
    let ItemFerragem {
        nome: nome_depois,
        codigo: _,
        revisao: _,
        tipo: tipo_depois,
        unidade: unidade_depois,
        pecas_por_unidade: pecas_depois,
        codigos_externos: codigos_depois,
        regra: regra_depois,
        conferido_em: _,
        forma: forma_depois,
    } = depois;

    let mut mudancas = Vec::new();
    troca_de_texto(
        &mut mudancas,
        "Nome",
        nome_antes.clone(),
        nome_depois.clone(),
    );
    troca_de_texto(
        &mut mudancas,
        "Tipo",
        tipo_antes.clone(),
        tipo_depois.clone(),
    );
    troca_de_texto(
        &mut mudancas,
        "Unidade de compra",
        unidade_antes.clone(),
        unidade_depois.clone(),
    );
    troca_de_texto(
        &mut mudancas,
        "Peças por unidade",
        pecas_antes.to_string(),
        pecas_depois.to_string(),
    );
    troca_de_texto(
        &mut mudancas,
        "Códigos em outros sistemas",
        texto_dos_codigos_externos(codigos_antes).unwrap_or_else(|| "nenhum".to_owned()),
        texto_dos_codigos_externos(codigos_depois).unwrap_or_else(|| "nenhum".to_owned()),
    );
    if forma_antes != forma_depois {
        mudancas.push(MudancaDaFicha {
            nome: "Forma no desenho 3D".to_owned(),
            antes: Some("a do projeto".to_owned()),
            depois: Some("a do catálogo".to_owned()),
        });
    }

    let medidas_antes = medidas_da_regra(regra_antes);
    let medidas_depois = medidas_da_regra(regra_depois);
    for d in &medidas_depois {
        match medidas_antes.iter().find(|a| a.nome == d.nome) {
            Some(a) if a.valor == d.valor => {}
            Some(a) => mudancas.push(MudancaDaFicha {
                nome: d.nome.clone(),
                antes: Some(a.valor.clone()),
                depois: Some(d.valor.clone()),
            }),
            None => mudancas.push(MudancaDaFicha {
                nome: d.nome.clone(),
                antes: None,
                depois: Some(d.valor.clone()),
            }),
        }
    }
    for a in &medidas_antes {
        if !medidas_depois.iter().any(|d| d.nome == a.nome) {
            mudancas.push(MudancaDaFicha {
                nome: a.nome.clone(),
                antes: Some(a.valor.clone()),
                depois: None,
            });
        }
    }
    mudancas
}

/// Uma linha de texto que muda: só entra se os dois lados são diferentes.
fn troca_de_texto(mudancas: &mut Vec<MudancaDaFicha>, nome: &str, antes: String, depois: String) {
    if antes != depois {
        mudancas.push(MudancaDaFicha {
            nome: nome.to_owned(),
            antes: Some(antes),
            depois: Some(depois),
        });
    }
}

/// Confere o conferente: os espaços das pontas saem, os espaços internos e os caracteres de
/// controle viram um espaço só. Vazio ou com mais de 80 caracteres, recusa. A data tem de ser
/// `AAAA-MM-DD` (mês de 1 a 12, dia de 1 a 31).
pub fn nova_conferencia(por: &str, data: &str) -> Result<Conferencia, String> {
    let por = por
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if por.is_empty() {
        return Err("diga quem conferiu".to_owned());
    }
    if por.chars().count() > MAXIMO_DE_CARACTERES_DO_CONFERENTE {
        return Err(format!(
            "o nome de quem conferiu tem no máximo {MAXIMO_DE_CARACTERES_DO_CONFERENTE} caracteres"
        ));
    }
    if !data_valida(data) {
        return Err(format!(
            "a data da conferência tem de ser AAAA-MM-DD, e {data:?} não é"
        ));
    }
    Ok(Conferencia {
        data: data.to_owned(),
        por,
    })
}

fn data_valida(data: &str) -> bool {
    let b = data.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digitos = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digitos(0..4) && digitos(5..7) && digitos(8..10)) {
        return false;
    }
    let mes: u32 = data[5..7].parse().unwrap_or(0);
    let dia: u32 = data[8..10].parse().unwrap_or(0);
    (1..=12).contains(&mes) && (1..=31).contains(&dia)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn data_precisa_ser_aaaa_mm_dd() {
        assert!(data_valida("2026-12-24"));
        assert!(!data_valida("24/12/2026"));
        assert!(!data_valida("2026-13-01"));
        assert!(!data_valida("2026-12-32"));
        assert!(!data_valida("2026-1-01"));
        assert!(!data_valida("２026-12-24"));
    }
}
