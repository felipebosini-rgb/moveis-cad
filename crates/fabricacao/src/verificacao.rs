//! Travas antes de exportar: as verificações de fabricação `FB001`..`FB019`, `FB025` e `FB026`, mais as `CH` do
//! pacote `chapas`, num relatório só.
//!
//! | Código | O que confere | Nível |
//! | --- | --- | --- |
//! | FB001 | Peça menor que a mínima ou maior que a máxima do perfil, ou com medida de corte zero ou negativa | Erro |
//! | FB002 | Peça que não cabe na chapa inteira menos o refilo, na medida de corte e **com o veio** (chapa com veio: a peça com veio não gira). Mesma regra do plano de corte ([`crate::plano_corte::orientacoes_que_cabem`]) | Erro |
//! | FB003 | Espessura que o fornecedor não trabalha | Erro |
//! | FB004 | Furo com diâmetro fora das brocas do perfil | Erro só de usinagem |
//! | FB005 | Profundidade (a que vai ao DXF, já com o desconto da fita) maior que a máxima da máquina | Erro só de usinagem |
//! | FB006 | Usinagem numa face que a máquina não usina: vira operação de bancada | Aviso |
//! | FB007 | Material (com a coluna `Material`), ferragem (com a coluna `Material`) ou fita (se o perfil escreve a fita por código e tem a coluna que a leva: de borda, de borda inclinada ou de fita da borda inclinada) sem código externo para o sistema do perfil | Aviso |
//! | FB008 | Fita mais estreita que a espessura da chapa | Erro |
//! | FB009 | Ferragem com regra de furação não conferida com a ficha técnica | Erro só de usinagem |
//! | FB010 | Móvel gerado por versão do motor diferente da deste programa (anterior: recalcular; mais nova: atualizar o programa) | Erro |
//! | FB011 | Medida escrita na lista (corte, final, espessura, chapa) com mais precisão que as casas do perfil | Aviso |
//! | FB012 | Ambiente sem código fixo, móvel sem número fixo ou chapa sem número fixo (o número da peça não é confiável) | Erro |
//! | FB013 | Usinagem que o DXF não leva e que não é de bancada (rasgo ou rebaixo de borda, recorte sem a face principal usinada, furo de borda que não alcança a peça cortada, geometria degenerada) | Aviso |
//! | FB014 | Furo fora do contorno de corte (círculo de face que não cabe, furo de borda além da borda): no nesting furaria a peça vizinha. Rasgo, rebaixo e recorte são recortados pelo contorno, sem erro | Erro só de usinagem |
//! | FB015 | Chapa com veio cadastrada com comprimento menor que a largura (o veio corre ao longo do comprimento: provável cadastro com as medidas trocadas) | Aviso |
//! | FB016 | Peça com fitas inclinadas (arestas de recorte com fita, o canto diagonal) de materiais diferentes: o orçamento conta só a de maior comprimento | Aviso |
//! | FB017 | Borda inclinada (canto diagonal) com fita que o DXF antes da fita não consegue descontar (o deslocamento cruzaria o contorno ou zeraria a área): o recorte sai sem o desconto e a peça sai a espessura da fita a mais naquela borda | Aviso |
//! | FB018 | Origem do perfil que inverte a figura no DXF (espelho: a peça sai espelhada no arquivo; os cantos opostos na diagonal só giram e não avisam). Uma vez por exportação, não por peça | Aviso |
//! | FB019 | Com o DXF por chapa: usinagem do verso e furo de borda que não vão ao DXF da chapa (se fazem depois do corte), uma por peça | Aviso |
//! | FB020 | Falta ferramenta para a operação: nenhuma broca ou fresa do uso serve (diâmetro, uso ou comprimento para a profundidade) | Erro (só o G-code) |
//! | FB021 | Geometria que a fresa não faz: fresa mais larga que o rasgo, rebaixo ou recorte; gargalo que a fresa não alcança (a área pedida, de rasgo, rebaixo, entalhe de borda ou recorte interno, é comparada com a abertura da fresa, ver `trajetoria/varredura.rs`); raio maior que o espaço entre peças numa ponta aberta na borda; recorte ou contorno que se parte em mais de uma parte | Erro (só o G-code) |
//! | FB022 | Peça pequena (menos de `area_da_peca_pequena` cm²) sem pele, ou com pele que não é menor que a chapa (sai sem pele): o vácuo segura pouco, uma por peça | Aviso |
//! | FB023 | Chapa maior que a mesa, ou a fresa sai da mesa (centro fora de `0..tamanho`; com o comprimento da chapa em Y, os limites trocam): o refilo é menor que o raio da fresa, aumente o refilo | Erro (só o G-code) |
//! | FB024 | Furo escareado na face principal: a trajetória faz reto (o escareado é de bancada), uma vez por peça, com a quantidade | Aviso |
//! | FB025 | A lista não leva um dado da peça (borda inclinada, observação do arremate, aviso de recorte, ou veio na largura sem a coluna `Veio` e com o primeiro lado no comprimento) porque o perfil não tem a coluna: um aviso por dado, com os números das peças (até dez). Só com a lista ligada | Aviso |
//! | FB026 | Peça com material "A definir" (a marca provisória da caixa, da frente, do fundo ou do desenho livre): o móvel não sai até escolher os materiais dele. Um erro por móvel, com a quantidade de peças | Erro |
//! | PF001 | Perfil inválido (`Perfil::validar`): a trajetória não monta; a mensagem diz o campo | Erro (só o G-code) |
//! | PF002 | Cadastro ou plano que a trajetória não tem: sem `maquina.corte`, sem arranjo livre (`plano.nesting`, a serra não tem espaço de fresa), ou plano de corte que não sai | Erro (só o G-code) |
//! | IN001 | Erro interno: a conferência final da trajetória achou um movimento abaixo de `-(espessura + passar)` ou um rápido abaixo da altura segura. É defeito do programa, não do cadastro; a trajetória não sai | Erro (só o G-code) |
//! | PF003 | Falta `maquina.gcode`: não se sabe como a máquina lê o programa | Erro (só o G-code) |
//! | PF004 | Máquina sem troca automática e chapa com mais de uma ferramenta: ainda não sai um arquivo por ferramenta | Erro (só o G-code) |
//! | PF005 | Máquina de exemplo (`maquina.de_exemplo`): as velocidades e alturas são inventadas, então o G-code não sai | Erro (só o G-code) |
//! | IN002 | Erro interno do gerador de G-code. É defeito do programa, não do cadastro | Erro (só o G-code) |
//! | IN003 | O conferidor releu o programa pronto e ele não faz a trajetória: modelo de linha errado em `maquina.gcode`, ou defeito do programa | Erro (só o G-code) |
//! | GC001 | O que o conferidor não sabe julgar no programa (um M que ele não conhece, M7 a M9, um modo que o programa não diz, a origem dita tarde ou trocada, várias ferramentas sem G43), um por texto diferente; as chapas e as linhas vêm em `SaidaGcode::onde_dos_avisos`, fora da mensagem, que é a chave do "ciente" | Aviso |
//! | GC002 | Saiu G-code: o programa não foi validado em máquina. Um por exportação | Aviso |
//!
//! Os do G-code vêm de [`crate::saida_gcode`]; o `FB023` também sai dali quando um movimento, já nas
//! coordenadas da máquina, passa do curso. Qualquer erro dele segura os programas de todas as chapas, e
//! nenhuma outra saída.
//!
//! `PF001` e `PF002` (e `FB020` a `FB023`, `IN001`) bloqueiam só o G-code ([`Saidas::SO_GCODE`]), nunca as
//! outras saídas. Com o G-code ligado no perfil, todos entram na lista da exportação; se algum erro o
//! segura, os avisos que só interessam a ele (`FB022`, `FB024`, `GC001`) saem dela.
//! `GC001` e `GC002` pedem ciência um a um ([`ciencia_um_a_um`]): "ciência a todos" não os marca.
//! A conferência final da trajetória (nenhum movimento abaixo de espessura mais passar, nenhum rápido
//! abaixo da altura segura) não é uma trava de cadastro: um desvio é erro interno, `IN001`.
//!
//! **O que cada erro bloqueia** está em [`Verificacao::bloqueia`]: todo erro bloqueia todas as
//! saídas, menos `FB004`, `FB005`, `FB009` e `FB014`, que bloqueiam só as de usinagem (DXF, G-code e a furação marcada na
//! etiqueta); lista e orçamento saem. Com `chapas` (DXF por chapa, ver [`crate::dxf`]) ou `gcode` ligado as
//! travas de usinagem valem do mesmo jeito. Aviso nunca bloqueia: pede ciência do usuário.
//!
//! `FB004`, `FB005` e `FB006` só valem se o perfil liga DXF ou etiquetas (sem saída de usinagem
//! a broca e a face da máquina não importam). `FB013` e `FB017` só valem com o DXF ligado (por peça ou por chapa), e o `FB018` com o DXF por peça (a origem do perfil não se aplica à chapa). O `FB014` roda com o DXF ligado ou com etiquetas que mostram furos no croqui (furo fora do contorno não se desenha). Quando a medida enviada é a final, `FB001`
//! olha a final; quando é a de corte, olha a de corte. As comparações de tamanho do `FB001` usam o lado
//! maior e o lado menor, sem considerar giro e sem veio; o `FB002` considera o veio (o da chapa
//! corre ao longo do comprimento dela) como o plano de corte.

use std::collections::{BTreeMap, BTreeSet};

use chapas::VERSAO_MOTOR;
use modelo::{
    Ambiente, Borda, Chapa, Face, Id, ItemFerragem, Material, Medida, Movel, OrigemUsinagem,
    Projeto, RefObjeto, TipoMaterial, Usinagem, Veio,
};

use crate::exportar::sanear_nome;
use crate::lista::{dados_da_chapa, lados_na_lista, observacao_do_arremate};
use crate::peca::{PecaFabricacao, ferragens_do_projeto};
use crate::perfil::{
    ArquivoPor, CampoColuna, Canto, FitaComo, LadoDaPeca, MedidaEnviada, Perfil, PrimeiroLado,
    TamanhoPeca,
};
use crate::plano_corte::{Orientacao, orientacao_do_veio, orientacoes_que_cabem};
use crate::plano_dxf::{Destino, furo_de_borda, planejar};

/// Gravidade de uma verificação.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Nivel {
    /// Não pode ser aceito: bloqueia as saídas de [`Verificacao::bloqueia`].
    Erro,
    /// Pede ciência do usuário e fica registrado no resumo.
    Aviso,
    /// Só informa.
    Informacao,
}

/// Conjunto de saídas, usado para dizer o que uma verificação bloqueia.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Saidas {
    pub lista: bool,
    pub orcamento: bool,
    /// Etiquetas (texto, medidas, croqui).
    pub etiquetas: bool,
    /// Furação marcada na etiqueta (saída de usinagem; a etiqueta sem furos não depende dela).
    pub furacao_na_etiqueta: bool,
    pub dxf: bool,
    pub plano: bool,
    /// Um DXF por chapa (arranjo livre): saída de usinagem, como o DXF por peça.
    pub chapas: bool,
    /// O programa da máquina (G-code), um por chapa: saída de usinagem.
    pub gcode: bool,
}

impl Saidas {
    pub const NENHUMA: Saidas = Saidas {
        lista: false,
        orcamento: false,
        etiquetas: false,
        furacao_na_etiqueta: false,
        dxf: false,
        plano: false,
        chapas: false,
        gcode: false,
    };

    pub const TODAS: Saidas = Saidas {
        lista: true,
        orcamento: true,
        etiquetas: true,
        furacao_na_etiqueta: true,
        dxf: true,
        plano: true,
        chapas: true,
        gcode: true,
    };

    /// Só as saídas de usinagem: DXF, DXF por chapa, G-code e furação na etiqueta.
    pub const SO_USINAGEM: Saidas = Saidas {
        furacao_na_etiqueta: true,
        dxf: true,
        chapas: true,
        gcode: true,
        ..Saidas::NENHUMA
    };

    /// Só o G-code: os erros da trajetória e do próprio programa não seguram mais nada.
    pub const SO_GCODE: Saidas = Saidas {
        gcode: true,
        ..Saidas::NENHUMA
    };

    /// União: bloqueada em qualquer um dos dois.
    pub const fn une(self, outra: Saidas) -> Saidas {
        Saidas {
            lista: self.lista || outra.lista,
            orcamento: self.orcamento || outra.orcamento,
            etiquetas: self.etiquetas || outra.etiquetas,
            furacao_na_etiqueta: self.furacao_na_etiqueta || outra.furacao_na_etiqueta,
            dxf: self.dxf || outra.dxf,
            plano: self.plano || outra.plano,
            chapas: self.chapas || outra.chapas,
            gcode: self.gcode || outra.gcode,
        }
    }

    /// Interseção: ligada nos dois.
    pub const fn e(self, outra: Saidas) -> Saidas {
        Saidas {
            lista: self.lista && outra.lista,
            orcamento: self.orcamento && outra.orcamento,
            etiquetas: self.etiquetas && outra.etiquetas,
            furacao_na_etiqueta: self.furacao_na_etiqueta && outra.furacao_na_etiqueta,
            dxf: self.dxf && outra.dxf,
            plano: self.plano && outra.plano,
            chapas: self.chapas && outra.chapas,
            gcode: self.gcode && outra.gcode,
        }
    }

    pub const fn e_vazia(self) -> bool {
        !(self.lista
            || self.orcamento
            || self.etiquetas
            || self.furacao_na_etiqueta
            || self.dxf
            || self.plano
            || self.chapas
            || self.gcode)
    }
}

/// Um achado do relatório de fabricação (`FB...`) ou uma verificação `CH` do pacote `chapas`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verificacao {
    /// `FB001`..`FB019`, `FB025` e `FB026`, ou `CH001`.. para as do pacote `chapas`.
    pub codigo: &'static str,
    pub nivel: Nivel,
    /// Diz o que está errado e o que fazer, com as medidas no texto.
    pub mensagem: String,
    /// Saídas que este achado bloqueia: todas para erro (menos `FB004`, `FB005`, `FB009` e `FB014`, que são de usinagem), nenhuma para aviso.
    pub bloqueia: Saidas,
    /// Chapa (peça) envolvida, para a interface selecionar ao clicar.
    pub chapa: Option<Id<Chapa>>,
    pub movel: Option<Id<Movel>>,
    /// Item de ferragem do catálogo envolvido.
    pub ferragem: Option<Id<ItemFerragem>>,
    /// Número da peça (`A-03-12`), quando há uma peça.
    pub numero_peca: Option<String>,
    /// Só para as `CH`: o usuário já deu ciência neste aviso.
    pub aceito: bool,
}

impl Verificacao {
    fn nova(codigo: &'static str, nivel: Nivel, mensagem: String) -> Self {
        Verificacao {
            codigo,
            nivel,
            mensagem,
            bloqueia: if nivel == Nivel::Erro {
                Saidas::TODAS
            } else {
                Saidas::NENHUMA
            },
            chapa: None,
            movel: None,
            ferragem: None,
            numero_peca: None,
            aceito: false,
        }
    }

    pub(crate) fn da_peca(mut self, peca: &PecaFabricacao) -> Self {
        self.chapa = Some(peca.chapa);
        self.movel = Some(peca.movel);
        self.numero_peca = Some(peca.numero.clone());
        self
    }

    fn bloqueando(mut self, saidas: Saidas) -> Self {
        self.bloqueia = saidas;
        self
    }
}

/// Achado da trajetória ou do G-code (`FB020`..`FB023`, `PF`, `IN`): erro que bloqueia só o G-code,
/// e não as outras saídas. Um deles, em qualquer peça, esvazia a trajetória de todas as chapas (ver
/// [`crate::trajetoria`]).
pub(crate) fn achado_da_trajetoria(codigo: &'static str, mensagem: String) -> Verificacao {
    Verificacao::nova(codigo, Nivel::Erro, mensagem).bloqueando(Saidas::SO_GCODE)
}

/// Aviso da trajetória ou do G-code (`FB022`, `FB024`, `GC001`, `GC002`): pede ciência, não bloqueia a trajetória.
pub(crate) fn aviso_da_trajetoria(codigo: &'static str, mensagem: String) -> Verificacao {
    Verificacao::nova(codigo, Nivel::Aviso, mensagem)
}

/// Avisos que só interessam ao G-code: se ele não sai, não há do que dar ciência.
pub(crate) fn aviso_so_do_gcode(codigo: &str) -> bool {
    matches!(codigo, "FB022" | "FB024" | "GC001" | "GC002")
}

/// Avisos cuja ciência é dada um a um, nunca pelo "ciência a todos": dizem que o programa da máquina
/// tem algo que ninguém conferiu (`GC001`) e que ele não foi validado em máquina (`GC002`).
pub fn ciencia_um_a_um(codigo: &str) -> bool {
    matches!(codigo, "GC001" | "GC002")
}

/// O que o conjunto de verificações bloqueia: a união do `bloqueia` de cada erro.
pub fn saidas_bloqueadas(verificacoes: &[Verificacao]) -> Saidas {
    verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro)
        .fold(Saidas::NENHUMA, |acc, v| acc.une(v.bloqueia))
}

/// Roda as verificações `CH` do pacote `chapas` e as converte para o relatório de fabricação:
/// erro bloqueia todas as saídas.
pub fn verificar_chapas(projeto: &Projeto) -> Vec<Verificacao> {
    chapas::verificar(projeto)
        .into_iter()
        .map(|a| {
            let nivel = match a.nivel {
                chapas::verificacao::Nivel::Erro => Nivel::Erro,
                chapas::verificacao::Nivel::Aviso => Nivel::Aviso,
                chapas::verificacao::Nivel::Informacao => Nivel::Informacao,
            };
            let chapa = a.objetos.iter().find_map(|o| match o {
                RefObjeto::Chapa(id) => Some(*id),
                _ => None,
            });
            let mut v = Verificacao::nova(a.codigo.as_str(), nivel, a.mensagem);
            v.chapa = chapa;
            v.movel = a.movel;
            v.aceito = a.aceito;
            v
        })
        .collect()
}

fn mm(m: Medida) -> String {
    format!("{} mm", m.mm())
}

fn lados(a: Medida, b: Medida) -> (Medida, Medida) {
    (a.max(b), a.min(b))
}

fn nome_borda(borda: Borda) -> &'static str {
    match borda {
        Borda::C1 => "C1",
        Borda::C2 => "C2",
        Borda::L1 => "L1",
        Borda::L2 => "L2",
    }
}

pub(crate) fn nome_face(face: Face) -> &'static str {
    match face {
        Face::Principal => "principal",
        Face::Verso => "verso",
        Face::C1 => "borda C1",
        Face::C2 => "borda C2",
        Face::L1 => "borda L1",
        Face::L2 => "borda L2",
    }
}

/// Medidas (comprimento, largura) que o perfil envia para a peça.
fn medidas_enviadas(peca: &PecaFabricacao, perfil: &Perfil) -> (Medida, Medida) {
    match perfil.medidas.medida_enviada {
        MedidaEnviada::Final => (peca.comprimento_final, peca.largura_final),
        MedidaEnviada::Corte => (peca.comprimento_corte, peca.largura_corte),
    }
}

/// Roda as verificações `FB001`..`FB019`, `FB025` e `FB026` do perfil sobre as peças e o projeto. A saída é
/// determinística: por código e, dentro do código, na ordem das peças.
pub fn verificar(projeto: &Projeto, perfil: &Perfil, pecas: &[PecaFabricacao]) -> Vec<Verificacao> {
    let mut v = Vec::new();
    fb001(perfil, pecas, &mut v);
    fb002(projeto, pecas, &mut v);
    fb015(projeto, pecas, &mut v);
    fb003(perfil, pecas, &mut v);
    // Qualquer saída de usinagem (DXF, DXF por chapa, G-code ou etiqueta) liga as travas de usinagem.
    // O G-code parte do mesmo desenho do DXF por chapa: vale a mesma conferência.
    let saidas = &perfil.identificacao.saidas;
    let chapas = saidas.chapas || saidas.gcode;
    let usina = saidas.dxf || saidas.etiquetas || chapas;
    if usina {
        fb004(perfil, pecas, &mut v);
        fb005(perfil, pecas, &mut v);
        fb006(perfil, pecas, &mut v);
    }
    // O FB013 é do DXF (por peça ou por chapa). O FB014 (só furos: o círculo inteiro tem de caber
    // no contorno de corte) roda com um DXF ligado ou com etiquetas com furos no croqui (furo
    // fora não se desenha).
    let furos_na_etiqueta =
        saidas.etiquetas && perfil.etiquetas.campos.furos && perfil.etiquetas.campos.croqui;
    if saidas.dxf || chapas {
        fb013(perfil, pecas, &mut v);
    }
    if saidas.dxf || chapas || furos_na_etiqueta {
        fb014(perfil, pecas, &mut v);
    }
    if chapas {
        fb019(perfil, pecas, &mut v);
    }
    fb007(projeto, perfil, pecas, &mut v);
    fb008(pecas, &mut v);
    fb009(projeto, pecas, &mut v);
    fb010(projeto, &mut v);
    fb011(projeto, perfil, pecas, &mut v);
    fb012(pecas, &mut v);
    fb016(projeto, pecas, &mut v);
    if saidas.dxf || chapas {
        fb017(perfil, pecas, &mut v);
    }
    if saidas.dxf {
        fb018(perfil, pecas, &mut v);
    }
    fb025(projeto, perfil, pecas, &mut v);
    fb026(projeto, pecas, &mut v);
    v
}

fn fb001(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let m = &perfil.medidas;
    for p in pecas {
        if p.comprimento_corte.um() <= 0 || p.largura_corte.um() <= 0 {
            v.push(
                Verificacao::nova(
                    "FB001",
                    Nivel::Erro,
                    format!(
                        "A peça {} ({}) tem medida de corte zero ou negativa ({} x {}): a fita ou o desconto do perfil consome a peça. Aumente a peça ou revise a fita.",
                        p.numero, p.nome, mm(p.comprimento_corte), mm(p.largura_corte)
                    ),
                )
                .da_peca(p),
            );
        }
        let (c, l) = medidas_enviadas(p, perfil);
        let (maior, menor) = lados(c, l);
        let fora = |limite: TamanhoPeca| limite.lados_ordenados();
        if let Some(min) = m.peca_minima {
            let (lmaior, lmenor) = fora(min);
            if maior < lmaior || menor < lmenor {
                v.push(
                    Verificacao::nova(
                        "FB001",
                        Nivel::Erro,
                        format!(
                            "A peça {} ({}) mede {} x {}, menor que a mínima do perfil ({} x {}). Aumente a peça ou use outro perfil.",
                            p.numero, p.nome, mm(c), mm(l), mm(lmaior), mm(lmenor)
                        ),
                    )
                    .da_peca(p),
                );
            }
        }
        if let Some(max) = m.peca_maxima {
            let (lmaior, lmenor) = fora(max);
            if maior > lmaior || menor > lmenor {
                v.push(
                    Verificacao::nova(
                        "FB001",
                        Nivel::Erro,
                        format!(
                            "A peça {} ({}) mede {} x {}, maior que a máxima do perfil ({} x {}). Divida a peça ou use outro perfil.",
                            p.numero, p.nome, mm(c), mm(l), mm(lmaior), mm(lmenor)
                        ),
                    )
                    .da_peca(p),
                );
            }
        }
    }
}

fn fb002(projeto: &Projeto, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    for p in pecas {
        let Some(TipoMaterial::Chapa {
            comprimento,
            largura,
            refilo,
            tem_veio,
            ..
        }) = projeto.materiais().obter(p.material).map(|m| &m.tipo)
        else {
            continue;
        };
        let util_c = *comprimento - *refilo - *refilo;
        let util_l = *largura - *refilo - *refilo;
        let cabe = orientacoes_que_cabem(
            *tem_veio,
            p.veio,
            i64::from(p.comprimento_corte.um()),
            i64::from(p.largura_corte.um()),
            i64::from(util_c.um()),
            i64::from(util_l.um()),
        );
        if cabe.is_empty() {
            let veio = match (*tem_veio, p.veio) {
                (true, Veio::Comprimento) => {
                    " Com o veio ao longo do comprimento da chapa a peça não pode girar."
                }
                (true, Veio::Largura) => {
                    " Com o veio na largura a peça fica girada na chapa (o veio corre ao longo do comprimento dela) e não pode girar de volta."
                }
                _ => "",
            };
            v.push(
                Verificacao::nova(
                    "FB002",
                    Nivel::Erro,
                    format!(
                        "A peça {} ({}) mede {} x {} de corte e não cabe na chapa inteira de {} x {} (área útil {} x {}, descontado o refilo de {}).{veio} Divida a peça.",
                        p.numero, p.nome, mm(p.comprimento_corte), mm(p.largura_corte),
                        mm(*comprimento), mm(*largura), mm(util_c), mm(util_l), mm(*refilo)
                    ),
                )
                .da_peca(p),
            );
        }
    }
}

/// `FB015`: o veio da chapa corre ao longo do comprimento; chapa com veio cadastrada com o
/// comprimento menor que a largura é quase sempre medida trocada (o veio ficaria invertido).
fn fb015(projeto: &Projeto, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let usados: BTreeSet<Id<Material>> = pecas.iter().map(|p| p.material).collect();
    for id in usados {
        let Some(m) = projeto.materiais().obter(id) else {
            continue;
        };
        if let TipoMaterial::Chapa {
            comprimento,
            largura,
            tem_veio: true,
            ..
        } = &m.tipo
            && comprimento < largura
        {
            v.push(Verificacao::nova(
                "FB015",
                Nivel::Aviso,
                format!(
                    "O material \"{}\" tem veio e está cadastrado com {} x {} (comprimento menor que a largura). O veio corre ao longo do comprimento da chapa: confira se as medidas não estão trocadas, senão o veio de todas as peças sai invertido.",
                    m.nome, mm(*comprimento), mm(*largura)
                ),
            ));
        }
    }
}

fn fb003(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let aceitas = &perfil.medidas.espessuras_aceitas;
    if aceitas.is_empty() {
        return;
    }
    for p in pecas {
        if !aceitas.contains(&p.espessura) {
            let lista: Vec<String> = aceitas.iter().map(|e| mm(*e)).collect();
            v.push(
                Verificacao::nova(
                    "FB003",
                    Nivel::Erro,
                    format!(
                        "A peça {} ({}) tem {} de espessura e o perfil só trabalha com {}. Troque o material ou use outro perfil.",
                        p.numero, p.nome, mm(p.espessura), lista.join(", ")
                    ),
                )
                .da_peca(p),
            );
        }
    }
}

fn fb004(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let brocas = &perfil.usinagem.brocas;
    if brocas.is_empty() {
        return;
    }
    for p in pecas {
        // Só o que o DXF desenha (como o FB005): furo de bancada não conta.
        let fora: BTreeSet<Medida> = planejar(perfil, p)
            .into_iter()
            .filter_map(|i| match (i.usinagem, i.destino) {
                (Usinagem::Furo { diametro, .. }, Destino::Desenha(_))
                    if !brocas.contains(diametro) =>
                {
                    Some(*diametro)
                }
                _ => None,
            })
            .collect();
        if fora.is_empty() {
            continue;
        }
        let lista: Vec<String> = fora.iter().map(|d| mm(*d)).collect();
        let brocas_txt: Vec<String> = brocas.iter().map(|d| mm(*d)).collect();
        v.push(
            Verificacao::nova(
                "FB004",
                Nivel::Erro,
                format!(
                    "A peça {} ({}) tem furo de {}, que não é broca do perfil (brocas: {}). Troque a ferragem ou o perfil.",
                    p.numero, p.nome, lista.join(", "), brocas_txt.join(", ")
                ),
            )
            .da_peca(p)
            .bloqueando(Saidas::SO_USINAGEM),
        );
    }
}

fn fb005(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let Some(maxima) = perfil.usinagem.profundidade_maxima else {
        return;
    };
    for p in pecas {
        // A profundidade que vai ao DXF (com o desconto da fita nas bordas, ver
        // `crate::dxf`), a mesma que o escritor usa; a que vai para a bancada não conta.
        let maior = planejar(perfil, p)
            .into_iter()
            .filter_map(|i| match i.destino {
                Destino::Desenha(d) if d.variaveis.passante != Some(true) => {
                    d.variaveis.profundidade
                }
                _ => None,
            })
            .max();
        if let Some(prof) = maior
            && prof > maxima
        {
            v.push(
                Verificacao::nova(
                    "FB005",
                    Nivel::Erro,
                    format!(
                        "A peça {} ({}) tem usinagem de {} de profundidade no DXF; a máquina do perfil vai até {}.",
                        p.numero, p.nome, mm(prof), mm(maxima)
                    ),
                )
                .da_peca(p)
                .bloqueando(Saidas::SO_USINAGEM),
            );
        }
    }
}

fn fb006(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    // A operação de bancada só sai na linha "Bancada: ..." da etiqueta; sem etiquetas não sai em
    // arquivo nenhum (o DXF a omite).
    let onde_sai_a_bancada = if perfil.identificacao.saidas.etiquetas {
        "sai só na etiqueta, na linha \"Bancada\""
    } else {
        "não sai em arquivo nenhum (as etiquetas estão desligadas no perfil): anote-a à mão"
    };
    for p in pecas {
        let mut faces: BTreeSet<Face> = BTreeSet::new();
        let mut operacoes = 0usize;
        for item in planejar(perfil, p) {
            let Destino::Omite(motivo) = item.destino else {
                continue;
            };
            if !motivo.e_de_bancada() {
                continue;
            }
            if let Some(face) = item.usinagem.face() {
                faces.insert(face);
            }
            operacoes += 1;
        }
        if operacoes == 0 {
            continue;
        }
        let nomes: Vec<&str> = faces.iter().map(|f| nome_face(*f)).collect();
        v.push(
            Verificacao::nova(
                "FB006",
                Nivel::Aviso,
                format!(
                    "A peça {} ({}) tem {} usinagem(ns) em face que a máquina do perfil não faz ({}): vira operação de bancada; {}.",
                    p.numero, p.nome, operacoes, nomes.join(", "), onde_sai_a_bancada

                ),
            )
            .da_peca(p),
        );
    }
}

/// Usinagem que o DXF não leva e que não é de bancada (isso é do `FB006`): rasgo e rebaixo em
/// borda, rasgo, rebaixo ou recorte inteiro fora do contorno, recorte sem a face principal usinada, furo de borda que não alcança a peça cortada,
/// geometria degenerada. Mesma regra do escritor ([`planejar`]); o aviso pede ciência antes
/// de exportar, e sem ela `exportar` não gera nada.
fn fb013(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    for p in pecas {
        let motivos: Vec<String> = planejar(perfil, p)
            .into_iter()
            .filter_map(|i| match i.destino {
                Destino::Omite(m) if !m.e_de_bancada() => Some(m.texto()),
                _ => None,
            })
            .collect();
        if motivos.is_empty() {
            continue;
        }
        v.push(
            Verificacao::nova(
                "FB013",
                Nivel::Aviso,
                format!(
                    "A peça {} ({}) tem {} usinagem(ns) que o DXF não leva: {}. Faça na bancada ou ajuste o projeto ou o perfil; sem ciência a exportação não sai.",
                    p.numero, p.nome, motivos.len(), motivos.join("; ")
                ),
            )
            .da_peca(p),
        );
    }
}

/// Furo que sai do contorno de corte: no nesting ele furaria a peça vizinha. Erro que
/// bloqueia só a usinagem; o escritor nem o desenha. Rasgo, rebaixo e recorte não entram: o
/// plano os recorta pelo contorno (e, se somem inteiros, é o `FB013`). Só furos contam (o círculo
/// inteiro tem de caber no contorno de corte). Roda com o DXF ligado ou com etiquetas que mostram
/// furos no croqui.
fn fb014(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    for p in pecas {
        let fora: Vec<String> = planejar(perfil, p)
            .into_iter()
            .filter_map(|i| match i.destino {
                Destino::Desenha(d) => d.fora_do_contorno,
                Destino::Omite(_) => None,
            })
            .collect();
        if fora.is_empty() {
            continue;
        }
        v.push(
            Verificacao::nova(
                "FB014",
                Nivel::Erro,
                format!(
                    "A peça {} ({}) tem furo fora do contorno de corte: {}. Corrija a posição no projeto (as medidas de corte descontam a fita).",
                    p.numero, p.nome, fora.join("; ")
                ),
            )
            .da_peca(p)
            .bloqueando(Saidas::SO_USINAGEM),
        );
    }
}

/// `FB019`: com o DXF por chapa, o verso e o furo de borda de uma peça não vão ao DXF da chapa
/// (a peça está cercada de material, e o verso fica para baixo). Eles iriam à máquina no DXF por
/// peça, então o aviso diz quantos são de cada e onde se fazem: depois do corte. Um aviso por
/// peça; pede ciência e não bloqueia.
fn fb019(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let por_peca = perfil.identificacao.saidas.dxf;
    let nao_leva = if perfil.identificacao.saidas.gcode {
        "o G-code e o DXF da chapa não levam"
    } else {
        "o DXF da chapa não leva"
    };
    for p in pecas {
        let (mut verso, mut borda) = (0usize, 0usize);
        for item in planejar(perfil, p) {
            let Destino::Desenha(d) = item.destino else {
                continue;
            };
            if d.fora_do_contorno.is_some() {
                continue;
            }
            if d.verso {
                verso += 1;
            } else if furo_de_borda(item.usinagem) {
                borda += 1;
            }
        }
        if verso == 0 && borda == 0 {
            continue;
        }
        let mut partes = Vec::new();
        if verso > 0 {
            partes.push(format!("{verso} usinagem(ns) no verso"));
        }
        if borda > 0 {
            partes.push(format!("{borda} furo(s) de borda"));
        }
        let onde = if por_peca {
            let nome = sanear_nome(&p.numero);
            let mut arquivos = Vec::new();
            if verso > 0 {
                arquivos.push(format!("dxf/{nome}_verso.dxf"));
            }
            if borda > 0 {
                arquivos.push(format!("dxf/{nome}.dxf"));
            }
            // O arquivo só é do grupo com o DXF por grupo e as peças iguais juntas na lista.
            let grupo = if perfil.usinagem.arquivo_por == ArquivoPor::Grupo
                && perfil.lista.agrupar_iguais
            {
                " (com o DXF por grupo, o arquivo é o do primeiro número do grupo)"
            } else {
                ""
            };
            format!(
                "No DXF por peça elas estão em {}{grupo}.",
                arquivos.join(" e ")
            )
        } else {
            "O DXF por peça está desligado no perfil: anote-as para a bancada.".to_owned()
        };
        v.push(
            Verificacao::nova(
                "FB019",
                Nivel::Aviso,
                format!(
                    "A peça {} ({}) tem {} que {nao_leva}: se fazem depois do corte. {onde}",
                    p.numero,
                    p.nome,
                    partes.join(" e ")
                ),
            )
            .da_peca(p),
        );
    }
}

/// As fitas que a lista escreve pelo código, na peça como a lista a escreve (girada, com o primeiro
/// lado no sentido do veio). Cada coluna de borda leva só o lado dela; a coluna de borda inclinada
/// leva todas as bordas inclinadas, e a de fita da borda inclinada só a principal. Uma coluna não
/// puxa as fitas das outras.
fn fitas_da_lista(perfil: &Perfil, p: &PecaFabricacao) -> Vec<Id<Material>> {
    let tem = |campo: CampoColuna| perfil.lista.colunas.iter().any(|c| c.campo == campo);
    let l = lados_na_lista(p, perfil.lista.primeiro_lado);
    let lados = [
        (CampoColuna::BordaYmin, l.c1),
        (CampoColuna::BordaYmax, l.c2),
        (CampoColuna::BordaXmin, l.l1),
        (CampoColuna::BordaXmax, l.l2),
    ];
    let mut fitas: Vec<Id<Material>> = lados
        .into_iter()
        .filter(|(campo, _)| tem(*campo))
        .filter_map(|(_, fita)| fita.map(|f| f.material))
        .collect();
    if tem(CampoColuna::BordaInclinada) {
        fitas.extend(p.bordas_inclinadas.iter().map(|b| b.material));
    }
    if tem(CampoColuna::FitaDaBordaInclinada) {
        fitas.extend(p.borda_inclinada_principal().map(|b| b.material));
    }
    fitas
}

fn fb007(projeto: &Projeto, perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let Some(sistema) = perfil.identificacao.sistema_codigo_externo.as_deref() else {
        return;
    };
    // O código externo é escrito na lista, nas etiquetas e no plano de corte; o orçamento usa os
    // nomes do catálogo. Este aviso só olha a lista: com a lista desligada não há o que avisar (e
    // aviso não aceito trava a exportação).
    if !perfil.identificacao.saidas.lista {
        return;
    }
    // Onde a pessoa cadastra o código: a coluna do Marcenaria App, ou a aba da planilha do catálogo.
    let onde = if sistema == crate::perfil::SISTEMA_MARCENARIA_APP {
        "na coluna \"código no Marcenaria App\""
    } else {
        "na aba \"Códigos em outros sistemas\""
    };
    // O nome que a tela mostra: o do Marcenaria App como o catálogo o escreve.
    let nome_do_sistema = if sistema == crate::perfil::SISTEMA_MARCENARIA_APP {
        "Marcenaria App"
    } else {
        sistema
    };
    let cadastro = format!(
        "Cadastre o código {onde} da planilha do catálogo e use \"Trazer códigos do catálogo\"."
    );
    let conselho = format!(
        "{cadastro} Se o item não é do catálogo ou tem outra medida lá, troque-o no móvel pelo do catálogo."
    );
    // A ferragem tem outro último conselho: a atualização é pelo catálogo da empresa, não pelo móvel.
    let conselho_da_ferragem = format!(
        "{cadastro} Se ela tem outra medida no catálogo, use \"Atualizar ferragens do projeto\" em Móveis > Catálogo da empresa; se não é do catálogo, troque-a no móvel."
    );
    // Código em branco vale como ausente: a lista também cai no nome do catálogo.
    let sem_codigo = |codigos: &BTreeMap<String, String>| {
        codigos.get(sistema).is_none_or(|c| c.trim().is_empty())
    };
    // Só avisa do que a lista escreve. O material sai por código só com a coluna `Material` (sem
    // ela, sai o nome do catálogo, com ou sem código). A fita sai por código só com o perfil
    // escrevendo a fita assim, e só as que a coluna de cada borda leva (ver `fitas_da_lista`).
    let tem = |campo: CampoColuna| perfil.lista.colunas.iter().any(|c| c.campo == campo);
    let tem_material = tem(CampoColuna::Material);
    let fita_por_codigo = perfil.lista.fita_como == FitaComo::Codigo;
    let mut usados: BTreeSet<Id<Material>> = BTreeSet::new();
    for p in pecas {
        if tem_material {
            usados.insert(p.material);
        }
        if fita_por_codigo {
            usados.extend(fitas_da_lista(perfil, p));
        }
    }
    for id in usados {
        let Some(m) = projeto.materiais().obter(id) else {
            continue;
        };
        if sem_codigo(&m.codigos_externos) {
            let tipo = if m.e_fita() { "A fita" } else { "O material" };
            v.push(Verificacao::nova(
                "FB007",
                Nivel::Aviso,
                format!(
                    "{tipo} \"{}\" não tem código para \"{nome_do_sistema}\": sai o nome do catálogo. {conselho}",
                    m.nome
                ),
            ));
        }
    }
    // A ferragem só leva o código na coluna `Material`, e só quando o perfil inclui as ferragens na lista.
    if !perfil.lista.incluir_ferragens || !tem_material {
        return;
    }
    let itens: BTreeSet<Id<ItemFerragem>> = ferragens_do_projeto(projeto, perfil)
        .iter()
        .map(|f| f.item)
        .collect();
    for id in itens {
        let Some(item) = projeto.itens_ferragem().obter(id) else {
            continue;
        };
        if sem_codigo(&item.codigos_externos) {
            let mut achado = Verificacao::nova(
                "FB007",
                Nivel::Aviso,
                format!(
                    "A ferragem \"{}\" não tem código para \"{nome_do_sistema}\": sai o nome do catálogo. {conselho_da_ferragem}",
                    item.nome
                ),
            );
            achado.ferragem = Some(id);
            v.push(achado);
        }
    }
}

fn fb008(pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    for p in pecas {
        let estreitas: Vec<String> = p
            .fitas
            .iter()
            .filter(|(_, f)| f.largura < p.espessura)
            .map(|(b, f)| format!("{} ({})", nome_borda(b), mm(f.largura)))
            .collect();
        if !estreitas.is_empty() {
            v.push(
                Verificacao::nova(
                    "FB008",
                    Nivel::Erro,
                    format!(
                        "A peça {} ({}) tem {} de espessura e a fita nas bordas {} é mais estreita. Use fita da largura da chapa ou mais larga.",
                        p.numero, p.nome, mm(p.espessura), estreitas.join(", ")
                    ),
                )
                .da_peca(p),
            );
        }
    }
}

/// As ferragens do projeto que furam alguma peça, conferidas ou não: item -> números das peças
/// (sem repetir) que ele fura. Serve à trava FB009 e ao resumo (a seção de furação das
/// ferragens).
pub(crate) fn ferragens_que_furam<'a>(
    projeto: &Projeto,
    pecas: &'a [PecaFabricacao],
) -> BTreeMap<Id<ItemFerragem>, Vec<&'a str>> {
    let mut por_item: BTreeMap<Id<ItemFerragem>, Vec<&'a str>> = BTreeMap::new();
    for p in pecas {
        for u in &p.usinagens {
            let OrigemUsinagem::Ferragem(id) = u.origem() else {
                continue;
            };
            let Some(aplicada) = projeto.ferragens().obter(id) else {
                continue;
            };
            if projeto.itens_ferragem().obter(aplicada.item).is_none() {
                continue;
            }
            let numeros = por_item.entry(aplicada.item).or_default();
            if !numeros.contains(&p.numero.as_str()) {
                numeros.push(p.numero.as_str());
            }
        }
    }
    por_item
}

fn fb009(projeto: &Projeto, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let por_item = ferragens_que_furam(projeto, pecas);
    // Só as não conferidas com a ficha técnica entram no achado.
    let por_item: BTreeMap<Id<ItemFerragem>, Vec<&str>> = por_item
        .into_iter()
        .filter(|(id, _)| {
            projeto
                .itens_ferragem()
                .obter(*id)
                .is_some_and(|item| item.conferido_em.is_none())
        })
        .collect();
    for (id, numeros) in por_item {
        let Some(item) = projeto.itens_ferragem().obter(id) else {
            continue;
        };
        let mostrar: Vec<&str> = numeros.iter().take(4).copied().collect();
        let resto = numeros.len().saturating_sub(mostrar.len());
        let mut pecas_txt = mostrar.join(", ");
        if resto > 0 {
            pecas_txt.push_str(&format!(" e mais {resto}"));
        }
        let mut achado = Verificacao::nova(
            "FB009",
            Nivel::Erro,
            format!(
                "A regra de furação de \"{}\" não foi conferida com a ficha técnica e fura {} peça(s) ({pecas_txt}). Confira a furação no catálogo da empresa; enquanto isso o DXF e a furação na etiqueta ficam bloqueados (lista e orçamento saem).",
                item.nome,
                numeros.len()
            ),
        )
        .bloqueando(Saidas::SO_USINAGEM);
        achado.ferragem = Some(id);
        v.push(achado);
    }
}

fn fb010(projeto: &Projeto, v: &mut Vec<Verificacao>) {
    for (id, movel) in projeto.moveis().iter() {
        let Some(receita) = &movel.receita else {
            continue;
        };
        if receita.motor != VERSAO_MOTOR {
            let conselho = if receita.motor < VERSAO_MOTOR {
                "Recalcule o móvel antes de exportar."
            } else {
                "Ele é de um motor mais novo que o deste programa: atualize o programa (recalcular aqui rebaixaria o móvel)."
            };
            let mut achado = Verificacao::nova(
                "FB010",
                Nivel::Erro,
                format!(
                    "O móvel \"{}\" foi gerado pela versão {} do motor e a deste programa é a {}. {conselho}",
                    movel.nome, receita.motor, VERSAO_MOTOR
                ),
            );
            achado.movel = Some(id);
            v.push(achado);
        }
    }
}

/// Toda medida que a lista do perfil escreve com menos casas do que a peça tem: colunas de
/// corte, finais (a "enviada" do perfil), espessura e as da chapa inteira. Confere as medidas
/// como a lista as escreve (com o primeiro lado). Só quando o perfil liga a lista.
fn fb011(projeto: &Projeto, perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    if !perfil.identificacao.saidas.lista {
        return;
    }
    let tem = |campo: CampoColuna| perfil.lista.colunas.iter().any(|c| c.campo == campo);
    let (comp_corte, larg_corte) = (
        tem(CampoColuna::ComprimentoCorte),
        tem(CampoColuna::LarguraCorte),
    );
    let corte = perfil.medidas.medida_enviada == MedidaEnviada::Corte;
    for p in pecas {
        // As medidas como a lista as escreve (com o primeiro lado do perfil).
        let lados = lados_na_lista(p, perfil.lista.primeiro_lado);
        let (comp_env, larg_env) = match perfil.medidas.medida_enviada {
            MedidaEnviada::Final => (lados.comprimento_final, lados.largura_final),
            MedidaEnviada::Corte => (lados.comprimento_corte, lados.largura_corte),
        };
        let mut candidatas: Vec<(&str, Medida)> = Vec::new();
        if comp_corte {
            candidatas.push(("comprimento de corte", lados.comprimento_corte));
        }
        if larg_corte {
            candidatas.push(("largura de corte", lados.largura_corte));
        }
        // Com a medida enviada = corte, a coluna é a mesma de corte (não repete o aviso).
        // O rótulo segue a medida que a coluna escreve: com `medida_enviada = corte` a coluna
        // "Comprimento" leva o valor de corte, não o final.
        let (rot_comp, rot_larg) = if corte {
            ("comprimento de corte", "largura de corte")
        } else {
            ("comprimento final", "largura final")
        };
        if tem(CampoColuna::Comprimento) && !(corte && comp_corte) {
            candidatas.push((rot_comp, comp_env));
        }
        if tem(CampoColuna::Largura) && !(corte && larg_corte) {
            candidatas.push((rot_larg, larg_env));
        }
        if tem(CampoColuna::Espessura) {
            candidatas.push(("espessura", p.espessura));
        }
        // As da chapa inteira do cadastro, se a lista as escreve.
        if let Some((comp_chapa, larg_chapa, _)) = dados_da_chapa(projeto, p.material) {
            if tem(CampoColuna::ChapaComprimento) {
                candidatas.push(("comprimento da chapa", comp_chapa));
            }
            if tem(CampoColuna::ChapaLargura) {
                candidatas.push(("largura da chapa", larg_chapa));
            }
        }
        let partes: Vec<String> = candidatas
            .into_iter()
            .filter_map(|(rotulo, m)| {
                let r = perfil.arredondar(m);
                (r != m).then(|| format!("{rotulo} {} sai {}", mm(m), mm(r)))
            })
            .collect();
        if !partes.is_empty() {
            v.push(
                Verificacao::nova(
                    "FB011",
                    Nivel::Aviso,
                    format!(
                        "A peça {} ({}) tem medida com mais casas que as {} do perfil, e a lista arredonda: {}.",
                        p.numero, p.nome, perfil.medidas.casas_decimais, partes.join("; ")
                    ),
                )
                .da_peca(p),
            );
        }
    }
}

/// `FB016`: a peça tem bordas inclinadas de materiais de fita diferentes. O orçamento leva só a
/// de maior comprimento (ver [`PecaFabricacao::borda_inclinada_principal`]); o aviso diz qual.
fn fb016(projeto: &Projeto, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    for p in pecas {
        if p.bordas_inclinadas.len() < 2 {
            continue;
        }
        let Some(principal) = p.borda_inclinada_principal() else {
            continue;
        };
        let nome = projeto
            .materiais()
            .obter(principal.material)
            .map_or_else(String::new, |m| m.nome.clone());
        v.push(
            Verificacao::nova(
                "FB016",
                Nivel::Aviso,
                format!(
                    "A peça {} ({}) tem fitas inclinadas de materiais diferentes: o orçamento conta só a de {}.",
                    p.numero, p.nome, nome
                ),
            )
            .da_peca(p),
        );
    }
}

/// `FB017`: a borda inclinada (canto diagonal) leva fita que o DXF antes da fita não consegue
/// descontar: o deslocamento daria um contorno cruzado ou sem área, e o contorno sai como hoje.
/// Sem o desconto, a peça sai a espessura da fita maior naquela borda: a pessoa desconta no
/// fornecedor. Uma vez por peça.
fn fb017(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    for p in pecas {
        let sem_desconto = planejar(perfil, p)
            .into_iter()
            .find_map(|item| match item.destino {
                Destino::Desenha(d) => d.fita_sem_desconto,
                Destino::Omite(_) => None,
            });
        if let Some(espessura) = sem_desconto {
            v.push(
                Verificacao::nova(
                    "FB017",
                    Nivel::Aviso,
                    format!(
                        "A peça {} ({}) tem fita de {} na borda inclinada (canto diagonal) que o DXF antes da fita não consegue descontar: o contorno sai sem o desconto e a borda fica essa espessura maior. Desconte a fita nessa borda no fornecedor.",
                        p.numero, p.nome, mm(espessura)
                    ),
                )
                .da_peca(p),
            );
        }
    }
}

/// `FB018`: a origem do perfil inverte a figura no DXF: a peça sai espelhada no arquivo. A
/// máquina ou o fornecedor precisa ler com a mesma origem, senão os furos saem do lado errado.
/// Uma vez por exportação (não por peça) e nunca bloqueia.
fn fb018(perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let origem = perfil.usinagem.origem;
    if pecas.is_empty() || !origem.espelha_a_figura() {
        return;
    }
    let canto = match origem.canto {
        Canto::InferiorEsquerdo => "inferior esquerdo",
        Canto::InferiorDireito => "inferior direito",
        Canto::SuperiorEsquerdo => "superior esquerdo",
        Canto::SuperiorDireito => "superior direito",
    };
    let eixo = match origem.eixo_x {
        LadoDaPeca::Comprimento => "comprimento",
        LadoDaPeca::Largura => "largura",
    };
    v.push(Verificacao::nova(
        "FB018",
        Nivel::Aviso,
        format!(
            "A origem do perfil (canto {canto}, X ao longo do {eixo}) espelha a figura no DXF: a peça sai espelhada no arquivo. A máquina ou o fornecedor precisa ler com a mesma origem, senão os furos saem do lado errado. Faça uma peça de teste antes de produzir."
        ),
    ));
}

/// `FB025`: a lista não leva um dado que a peça tem. São quatro: a borda inclinada (canto diagonal
/// com fita), a observação do arremate (sobra para recorte em obra), o aviso de recorte (peça que não
/// é um retângulo, sem a coluna de observação; não repete a peça que só tem canto diagonal com fita,
/// o `so_tem_chanfro`, que a borda já avisa) e o veio na largura, que sem a coluna `Veio`
/// e com o primeiro lado no comprimento não aparece na lista (o fornecedor pode cortar com o veio
/// atravessado). Um aviso por dado e por exportação (não por peça), com os números das peças (até
/// dez, depois "e mais N"). Só com a lista ligada: sem ela não há lista que perca o dado.
fn fb025(projeto: &Projeto, perfil: &Perfil, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    if !perfil.identificacao.saidas.lista {
        return;
    }
    let tem = |campo: CampoColuna| perfil.lista.colunas.iter().any(|c| c.campo == campo);
    // As duas colunas da borda inclinada (as do orçamento) levam só a maior borda da peça: a peça
    // com uma borda só fica coberta por elas, a com duas ou mais não.
    let duas_de_borda =
        tem(CampoColuna::FitaDaBordaInclinada) && tem(CampoColuna::ComprimentoDaBordaInclinada);
    let com_borda: Vec<&str> = if tem(CampoColuna::BordaInclinada) {
        Vec::new()
    } else {
        pecas
            .iter()
            .filter(|p| match p.bordas_inclinadas.len() {
                0 => false,
                1 => !duas_de_borda,
                _ => true,
            })
            .map(|p| p.numero.as_str())
            .collect()
    };
    let com_observacao: Vec<&str> = if tem(CampoColuna::Observacao) {
        Vec::new()
    } else {
        pecas
            .iter()
            .filter(|p| observacao_do_arremate(p).is_some())
            .map(|p| p.numero.as_str())
            .collect()
    };
    // Sem a coluna de observação, a peça com recorte perde o aviso "com recorte: ver desenho". Ficam
    // de fora a peça já citada no achado da borda inclinada e a que tem borda inclinada e só recorte
    // chanfro (o canto diagonal): a borda a cobre. Com a coluna BordaInclinada, a lista não leva a
    // borda, então o disco com fita e a peça com chanfro e furo saem aqui (o recorte curvo e o furo
    // não são chanfro).
    let com_recorte: Vec<&str> = if tem(CampoColuna::Observacao) {
        Vec::new()
    } else {
        pecas
            .iter()
            .filter(|p| {
                let citada_na_borda = com_borda.contains(&p.numero.as_str());
                let so_chanfro = !p.bordas_inclinadas.is_empty() && p.so_tem_chanfro();
                p.tem_recorte() && !citada_na_borda && !so_chanfro
            })
            .map(|p| p.numero.as_str())
            .collect()
    };
    // Sem a coluna `Veio`, a lista só diz o sentido do veio pela ordem dos lados: com o primeiro lado
    // no comprimento, a peça de veio na largura (chapa com veio) sai como está e o veio atravessa.
    let na_largura: Vec<&str> =
        if tem(CampoColuna::Veio) || perfil.lista.primeiro_lado != PrimeiroLado::Comprimento {
            Vec::new()
        } else {
            pecas
                .iter()
                .filter(|p| {
                    let tem_veio = dados_da_chapa(projeto, p.material)
                        .is_some_and(|(_, _, com_veio)| com_veio);
                    matches!(
                        orientacao_do_veio(tem_veio, p.veio),
                        Orientacao::Fixa { girada: true }
                    )
                })
                .map(|p| p.numero.as_str())
                .collect()
        };
    if !na_largura.is_empty() {
        v.push(Verificacao::nova(
            "FB025",
            Nivel::Aviso,
            format!(
                "A lista não diz que o veio corre na largura de {} peça(s) ({}): o fornecedor pode cortar com o veio atravessado. Inclua a coluna Veio no perfil, ou use o primeiro lado no sentido do veio.",
                na_largura.len(),
                numeros_para_aviso(&na_largura)
            ),
        ));
    }
    // Com as duas colunas, só a peça de duas ou mais bordas fica de fora: o aviso diz que elas
    // levam só a maior e pede a `BordaInclinada`, senão o usuário acha que a coluna já está lá.
    let coluna_da_borda = if duas_de_borda {
        "a coluna BordaInclinada (as colunas de fita e de comprimento da borda inclinada levam só a maior borda da peça)"
    } else {
        "a coluna de borda inclinada"
    };
    let achados = [
        (
            com_borda,
            "a borda inclinada (canto diagonal com fita)",
            coluna_da_borda,
        ),
        (
            com_observacao,
            "a observação do arremate (sobra para recorte em obra)",
            "a coluna de observação",
        ),
        (
            com_recorte,
            "o aviso de recorte (peça que não é um retângulo)",
            "a coluna de observação",
        ),
    ];
    for (numeros, dado, coluna) in achados {
        if numeros.is_empty() {
            continue;
        }
        v.push(Verificacao::nova(
            "FB025",
            Nivel::Aviso,
            format!(
                "A lista não leva {dado} de {} peça(s) ({}): o perfil não tem {coluna}. Inclua a coluna no perfil ou avise o fornecedor.",
                numeros.len(),
                numeros_para_aviso(&numeros)
            ),
        ));
    }
}

/// Os números de peça de um aviso: até dez, separados por vírgula, e o resto como "e mais N".
fn numeros_para_aviso(numeros: &[&str]) -> String {
    let mut lista = numeros
        .iter()
        .take(10)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    if numeros.len() > 10 {
        lista.push_str(&format!(" e mais {}", numeros.len() - 10));
    }
    lista
}

fn fb012(pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    let mut ambientes: BTreeSet<Id<Ambiente>> = BTreeSet::new();
    let mut moveis: BTreeSet<Id<Movel>> = BTreeSet::new();
    // Móvel -> (nome, quantas chapas sem número).
    let mut chapas: BTreeMap<Id<Movel>, (String, usize)> = BTreeMap::new();
    for p in pecas {
        if p.codigo_ambiente == 0 && ambientes.insert(p.ambiente) {
            v.push(Verificacao::nova(
                "FB012",
                Nivel::Erro,
                format!(
                    "O ambiente \"{}\" ainda não tem código fixo e o número das peças ({}) não vale. Abra o arquivo no programa (a abertura numera os arquivos antigos) e salve.",
                    p.nome_ambiente, p.numero
                ),
            ));
        }
        if p.numero_movel == 0 && moveis.insert(p.movel) {
            let mut achado = Verificacao::nova(
                "FB012",
                Nivel::Erro,
                format!(
                    "O móvel \"{}\" ainda não tem número fixo e o número das peças ({}) não vale. Numere os móveis antes de exportar.",
                    p.nome_movel, p.numero
                ),
            );
            achado.movel = Some(p.movel);
            v.push(achado);
        }
        if p.numero_na_peca == 0 {
            chapas
                .entry(p.movel)
                .or_insert_with(|| (p.nome_movel.clone(), 0))
                .1 += 1;
        }
    }
    for (movel, (nome, quantas)) in chapas {
        let mut achado = Verificacao::nova(
            "FB012",
            Nivel::Erro,
            format!(
                "O móvel \"{nome}\" tem {quantas} peça(s) sem número fixo e o número delas não vale. Abra o arquivo no programa (a abertura numera os arquivos antigos) e salve."
            ),
        );
        achado.movel = Some(movel);
        v.push(achado);
    }
}

/// `FB026`: a peça tem o material "A definir" (a marca provisória de `Material::a_definir`). O
/// pedido de corte não sai com um material que ainda não foi escolhido. Um erro por móvel, na ordem
/// em que o móvel aparece nas peças. A mensagem diz o móvel (ambiente e número) e quantas peças
/// dele estão nessa marca; o achado leva a primeira dessas peças, para a tela oferecer "Ver peça".
fn fb026(projeto: &Projeto, pecas: &[PecaFabricacao], v: &mut Vec<Verificacao>) {
    struct Grupo {
        movel: Id<Movel>,
        nome: String,
        ambiente: String,
        numero: u32,
        quantas: usize,
        primeira: Id<Chapa>,
    }
    let mut grupos: Vec<Grupo> = Vec::new();
    for p in pecas {
        let marcada = projeto
            .materiais()
            .obter(p.material)
            .is_some_and(Material::a_definir);
        if !marcada {
            continue;
        }
        match grupos.iter_mut().find(|g| g.movel == p.movel) {
            Some(g) => g.quantas += 1,
            None => grupos.push(Grupo {
                movel: p.movel,
                nome: p.nome_movel.clone(),
                ambiente: p.nome_ambiente.clone(),
                numero: p.numero_movel,
                quantas: 1,
                primeira: p.chapa,
            }),
        }
    }
    for g in grupos {
        let pecas_texto = if g.quantas == 1 {
            "1 peça".to_owned()
        } else {
            format!("{} peças", g.quantas)
        };
        let mut achado = Verificacao::nova(
            "FB026",
            Nivel::Erro,
            format!(
                "O móvel \"{}\" ({}, nº {}) tem {pecas_texto} com material a definir. Escolha os materiais do móvel antes de exportar.",
                g.nome, g.ambiente, g.numero
            ),
        );
        achado.movel = Some(g.movel);
        achado.chapa = Some(g.primeira);
        v.push(achado);
    }
}

#[cfg(test)]
mod testes {
    use modelo::{Conferencia, FerragemAplicada, Fitas, Origem};

    use super::*;
    use crate::peca::pecas_do_projeto;
    use crate::perfil::{Canto, LadoDaPeca, OrigemPeca, perfis_de_fabrica};
    use crate::testes_comuns::{Cena, cena, mm as med};

    fn perfil() -> Perfil {
        perfis_de_fabrica().remove(2)
    }

    fn rodar(c: &Cena, p: &Perfil) -> Vec<Verificacao> {
        let pecas = pecas_do_projeto(&c.projeto, p);
        verificar(&c.projeto, p, &pecas)
    }

    fn com_codigo<'a>(v: &'a [Verificacao], codigo: &str) -> Vec<&'a Verificacao> {
        v.iter().filter(|x| x.codigo == codigo).collect()
    }

    fn peca_simples(c: &mut Cena, comp: f64, larg: f64, esp: f64) -> Id<Chapa> {
        let chapa = c.chapa(1, comp, larg, esp, Fitas::default());
        c.inserir(chapa)
    }

    fn lim(c: f64, l: f64) -> Option<TamanhoPeca> {
        Some(TamanhoPeca {
            comprimento: med(c),
            largura: med(l),
        })
    }

    #[test]
    fn saidas_chapas_entram_nas_de_usinagem_e_nas_operacoes() {
        const { assert!(Saidas::SO_USINAGEM.chapas) };
        const { assert!(Saidas::TODAS.chapas) };
        const { assert!(!Saidas::NENHUMA.chapas) };
        let so_chapas = Saidas {
            chapas: true,
            ..Saidas::NENHUMA
        };
        assert!(!so_chapas.e_vazia());
        assert!(Saidas::NENHUMA.une(so_chapas).chapas);
        assert!(!Saidas::TODAS.e(Saidas::NENHUMA).chapas);
        assert!(Saidas::TODAS.e(so_chapas).chapas);
    }

    #[test]
    fn saida_gcode_entra_nas_de_usinagem_e_nas_operacoes() {
        const { assert!(Saidas::SO_USINAGEM.gcode && Saidas::TODAS.gcode) };
        const { assert!(!Saidas::NENHUMA.gcode && !Saidas::SO_GCODE.e_vazia()) };
        assert_eq!(Saidas::NENHUMA.une(Saidas::SO_GCODE), Saidas::SO_GCODE);
        assert_eq!(Saidas::SO_GCODE.une(Saidas::NENHUMA), Saidas::SO_GCODE);
        assert_eq!(Saidas::TODAS.e(Saidas::SO_GCODE), Saidas::SO_GCODE);
        assert_eq!(Saidas::SO_GCODE.e(Saidas::NENHUMA), Saidas::NENHUMA);
        // O achado da trajetória bloqueia o G-code e mais nada.
        let achado = achado_da_trajetoria("FB020", String::new());
        assert_eq!(saidas_bloqueadas(&[achado]), Saidas::SO_GCODE);
    }

    #[test]
    fn fb004_bloqueia_as_chapas_mesmo_sem_dxf_por_peca() {
        let mut c = cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::default());
        chapa.usinagens = vec![Cena::furo(100.0, 100.0, 5.0, 10.0)];
        c.inserir(chapa);
        let mut p = perfil();
        p.usinagem.brocas = vec![med(8.0)];
        p.identificacao.saidas.dxf = false;
        p.identificacao.saidas.etiquetas = false;
        assert!(com_codigo(&rodar(&c, &p), "FB004").is_empty());
        p.identificacao.saidas.chapas = true;
        let r = rodar(&c, &p);
        let fb004 = com_codigo(&r, "FB004");
        assert_eq!(fb004.len(), 1);
        assert_eq!(fb004[0].bloqueia, Saidas::SO_USINAGEM);
        assert!(fb004[0].bloqueia.chapas);
    }

    #[test]
    fn fb013_roda_com_as_chapas_ligadas() {
        // Recorte sem a face principal usinada: o DXF não leva (FB013).
        let c = cena_com(
            false,
            vec![recorte(&[(10.0, 10.0), (20.0, 10.0), (20.0, 20.0)])],
        );
        let mut p = perfil();
        p.usinagem.faces_usinadas = vec![Face::Verso];
        p.identificacao.saidas.dxf = false;
        p.identificacao.saidas.etiquetas = false;
        p.identificacao.saidas.chapas = false;
        assert!(com_codigo(&rodar(&c, &p), "FB013").is_empty());
        p.identificacao.saidas.chapas = true;
        assert_eq!(com_codigo(&rodar(&c, &p), "FB013").len(), 1);
    }

    /// Perfil de chapas: DXF e DXF por chapa ligados, nesting de fresa de 6 mm.
    fn perfil_de_chapas() -> Perfil {
        let mut p = perfil_dxf();
        p.identificacao.saidas.chapas = true;
        p.plano.nesting = Some(crate::perfil::ConfigNesting {
            diametro_da_fresa: Some(med(6.0)),
            folga: Medida::ZERO,
        });
        p
    }

    fn furo_com_face(face: Face, x: f64, y: f64) -> Usinagem {
        Usinagem::Furo {
            face,
            x: med(x),
            y: med(y),
            diametro: med(8.0),
            profundidade: med(10.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }
    }

    #[test]
    fn fb019_verso_e_furo_de_borda_so_com_chapas_ligadas_um_por_peca() {
        let c = cena_com(
            false,
            vec![
                furo_com_face(Face::Principal, 200.0, 200.0),
                furo_com_face(Face::Verso, 100.0, 100.0),
                furo_de_borda(Face::C1, 300.0, 9.0, 12.0),
            ],
        );
        // Sem o DXF por chapa, nenhum FB019.
        let mut p = perfil_dxf();
        p.plano.nesting = perfil_de_chapas().plano.nesting;
        assert!(com_codigo(&rodar(&c, &p), "FB019").is_empty());
        // Com ele: um aviso por peça, sem bloquear nada, dizendo quantas de cada e onde saem.
        let p = perfil_de_chapas();
        let r = rodar(&c, &p);
        let fb019 = com_codigo(&r, "FB019");
        assert_eq!(fb019.len(), 1, "{r:?}");
        assert_eq!(fb019[0].nivel, Nivel::Aviso);
        assert_eq!(fb019[0].bloqueia, Saidas::NENHUMA);
        let m = &fb019[0].mensagem;
        assert!(m.contains("1 usinagem(ns) no verso"), "{m}");
        assert!(m.contains("1 furo(s) de borda"), "{m}");
        assert!(m.contains("depois do corte"), "{m}");
        let numero = fb019[0].numero_peca.clone().unwrap_or_default();
        assert!(m.contains(&format!("dxf/{numero}_verso.dxf")), "{m}");
        assert!(m.contains(&format!("dxf/{numero}.dxf")), "{m}");
        // Sem o DXF por peça ligado, a mensagem diz que é para a bancada.
        let mut sem_dxf = p.clone();
        sem_dxf.identificacao.saidas.dxf = false;
        let r = rodar(&c, &sem_dxf);
        let m = &com_codigo(&r, "FB019")[0].mensagem;
        assert!(m.contains("bancada"), "{m}");
        assert!(!m.contains("dxf/"), "{m}");
    }

    #[test]
    fn fb019_nao_dispara_sem_verso_nem_furo_de_borda() {
        let c = cena_com(false, vec![furo_com_face(Face::Principal, 200.0, 200.0)]);
        assert!(com_codigo(&rodar(&c, &perfil_de_chapas()), "FB019").is_empty());
    }

    #[test]
    fn projeto_limpo_nao_dispara_nada() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        assert_eq!(rodar(&c, &perfil()), vec![]);
    }

    #[test]
    fn fb001_minima_e_maxima() {
        let mut c = cena();
        peca_simples(&mut c, 80.0, 40.0, 18.0);
        let mut p = perfil();
        assert!(com_codigo(&rodar(&c, &p), "FB001").is_empty());
        p.medidas.peca_minima = lim(100.0, 50.0);
        let r = rodar(&c, &p);
        assert_eq!(com_codigo(&r, "FB001").len(), 1);
        assert_eq!(r[0].nivel, Nivel::Erro);
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);
        // Peça girada (40 x 80) vale o mesmo; uma que cabe não dispara.
        p.medidas.peca_minima = lim(80.0, 40.0);
        assert!(com_codigo(&rodar(&c, &p), "FB001").is_empty());
        p.medidas.peca_minima = None;
        p.medidas.peca_maxima = lim(70.0, 50.0);
        assert_eq!(com_codigo(&rodar(&c, &p), "FB001").len(), 1);
        p.medidas.peca_maxima = lim(90.0, 50.0);
        assert!(com_codigo(&rodar(&c, &p), "FB001").is_empty());
    }

    #[test]
    fn fb002_peca_maior_que_a_chapa_util() {
        let mut c = cena();
        let id = peca_simples(&mut c, 2730.0, 500.0, 18.0);
        assert!(com_codigo(&rodar(&c, &perfil()), "FB002").is_empty());
        c.alterar_chapa(id, |ch| ch.comprimento = med(2731.0));
        let r = rodar(&c, &perfil());
        assert_eq!(com_codigo(&r, "FB002").len(), 1);
        assert_eq!(com_codigo(&r, "FB002")[0].chapa, Some(id));
    }

    #[test]
    fn fb015_chapa_com_veio_e_comprimento_menor_que_a_largura() {
        let mut c = cena();
        let mut m = crate::testes_comuns::chapa_mat("Freijó", 18.0);
        if let TipoMaterial::Chapa {
            tem_veio,
            comprimento,
            largura,
            ..
        } = &mut m.tipo
        {
            *tem_veio = true;
            *comprimento = med(1850.0);
            *largura = med(2750.0);
        }
        let mat = c.inserir(m);
        let mut ch = c.chapa(1, 500.0, 300.0, 18.0, Fitas::default());
        ch.material = mat;
        c.inserir(ch);
        let r = rodar(&c, &perfil());
        let fb015 = com_codigo(&r, "FB015");
        assert_eq!(fb015.len(), 1, "{r:?}");
        assert_eq!(fb015[0].nivel, Nivel::Aviso);
        assert!(fb015[0].mensagem.contains("Freijó"));
        // Sem veio, ou com o comprimento maior, não avisa.
        let mut c = cena();
        peca_simples(&mut c, 500.0, 300.0, 18.0);
        assert!(com_codigo(&rodar(&c, &perfil()), "FB015").is_empty());
    }

    #[test]
    fn fb001_medida_de_corte_zero_ou_negativa() {
        let mut c = cena();
        let fitas = Fitas {
            c1: None,
            c2: None,
            l1: Some(c.fita1),
            l2: Some(c.fita1),
        };
        let ch = c.chapa(1, 1.0, 300.0, 18.0, fitas);
        c.inserir(ch);
        let r = rodar(&c, &perfil());
        assert_eq!(com_codigo(&r, "FB001").len(), 1, "{r:?}");
        assert_eq!(com_codigo(&r, "FB001")[0].nivel, Nivel::Erro);
    }

    #[test]
    fn fb003_espessura_nao_aceita() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        let mut p = perfil();
        p.medidas.espessuras_aceitas = vec![med(18.0), med(15.0)];
        assert!(com_codigo(&rodar(&c, &p), "FB003").is_empty());
        p.medidas.espessuras_aceitas = vec![med(15.0)];
        assert_eq!(com_codigo(&rodar(&c, &p), "FB003").len(), 1);
    }

    #[test]
    fn fb004_broca_fora_do_perfil() {
        let mut c = cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::default());
        chapa.usinagens = vec![
            Cena::furo(100.0, 100.0, 5.0, 10.0),
            Cena::furo(200.0, 100.0, 8.0, 10.0),
        ];
        c.inserir(chapa);
        let mut p = perfil();
        p.usinagem.brocas = vec![med(8.0), med(35.0)];
        let r = rodar(&c, &p);
        assert_eq!(com_codigo(&r, "FB004").len(), 1);
        assert!(com_codigo(&r, "FB004")[0].mensagem.contains("5 mm"));
        p.usinagem.brocas = vec![med(5.0), med(8.0)];
        assert!(com_codigo(&rodar(&c, &p), "FB004").is_empty());
        // Brocas vazias = qualquer diâmetro.
        p.usinagem.brocas = vec![];
        assert!(com_codigo(&rodar(&c, &p), "FB004").is_empty());
        // Sem saída de usinagem ligada, a broca não importa.
        p.usinagem.brocas = vec![med(35.0)];
        p.identificacao.saidas.dxf = false;
        p.identificacao.saidas.etiquetas = false;
        assert!(com_codigo(&rodar(&c, &p), "FB004").is_empty());
    }

    #[test]
    fn fb005_profundidade_maxima() {
        let mut c = cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::default());
        chapa.usinagens = vec![Cena::furo(100.0, 100.0, 8.0, 15.0)];
        c.inserir(chapa);
        let mut p = perfil();
        p.usinagem.profundidade_maxima = Some(med(15.0));
        assert!(com_codigo(&rodar(&c, &p), "FB005").is_empty());
        p.usinagem.profundidade_maxima = Some(med(12.0));
        assert_eq!(com_codigo(&rodar(&c, &p), "FB005").len(), 1);
        p.usinagem.profundidade_maxima = None;
        assert!(com_codigo(&rodar(&c, &p), "FB005").is_empty());
    }

    #[test]
    fn fb006_face_que_a_maquina_nao_usina() {
        let mut c = cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::default());
        chapa.usinagens = vec![Usinagem::Furo {
            face: Face::C1,
            x: med(100.0),
            y: med(9.0),
            diametro: med(8.0),
            profundidade: med(20.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }];
        c.inserir(chapa);
        let mut p = perfil();
        let r = rodar(&c, &p);
        assert_eq!(com_codigo(&r, "FB006").len(), 1);
        assert_eq!(com_codigo(&r, "FB006")[0].nivel, Nivel::Aviso);
        // Aviso nunca bloqueia.
        assert_eq!(saidas_bloqueadas(&r), Saidas::NENHUMA);
        // A máquina usina a borda, mas não faz furo horizontal: ainda avisa.
        p.usinagem.faces_usinadas.push(Face::C1);
        assert_eq!(com_codigo(&rodar(&c, &p), "FB006").len(), 1);
        p.usinagem.aceita_furo_de_borda = true;
        assert!(com_codigo(&rodar(&c, &p), "FB006").is_empty());
    }

    #[test]
    fn fb006_furo_de_face_nao_dispara() {
        let mut c = cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::default());
        chapa.usinagens = vec![Cena::furo(100.0, 100.0, 8.0, 10.0)];
        c.inserir(chapa);
        assert!(com_codigo(&rodar(&c, &perfil()), "FB006").is_empty());
    }

    #[test]
    fn fb007_codigo_externo() {
        let mut c = cena();
        let chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::todas(Some(c.fita1)));
        c.inserir(chapa);
        let mut p = perfil();
        assert!(com_codigo(&rodar(&c, &p), "FB007").is_empty());
        p.identificacao.sistema_codigo_externo = Some("forn".into());
        // Fita escrita pelo nome (padrão): só o material avisa; o código da fita não é usado.
        assert_eq!(com_codigo(&rodar(&c, &p), "FB007").len(), 1);
        // Fita escrita como símbolo: também não usa o código.
        p.lista.fita_como = FitaComo::Simbolo;
        assert_eq!(com_codigo(&rodar(&c, &p), "FB007").len(), 1);
        // Fita escrita por código: um aviso para o material e um para a fita.
        p.lista.fita_como = FitaComo::Codigo;
        let r = rodar(&c, &p);
        assert_eq!(com_codigo(&r, "FB007").len(), 2);
        assert_eq!(saidas_bloqueadas(&r), Saidas::NENHUMA);
        let (mdf, fita) = (c.mdf18, c.fita1);
        c.projeto
            .transacao("codigos", |tx| {
                for id in [mdf, fita] {
                    tx.alterar(id, |m: &mut Material| {
                        m.codigos_externos.insert("forn".into(), "X1".into());
                    })?;
                }
                Ok(())
            })
            .unwrap();
        assert!(com_codigo(&rodar(&c, &p), "FB007").is_empty());
    }

    #[test]
    fn fb007_so_avisa_do_que_a_lista_escreve() {
        let mut c = cena();
        ferragem_na_peca(&mut c);
        let mut p = perfil();
        p.identificacao.sistema_codigo_externo = Some("forn".into());
        p.lista.fita_como = FitaComo::Codigo;
        let tudo = com_codigo(&rodar(&c, &p), "FB007").len();
        assert!(tudo >= 2, "material e ferragem avisam com a lista ligada");
        // Lista sem as ferragens: só material (e fita); a ferragem não leva código.
        p.lista.incluir_ferragens = false;
        let r = rodar(&c, &p);
        assert!(!com_codigo(&r, "FB007").is_empty());
        assert!(com_codigo(&r, "FB007").iter().all(|v| v.ferragem.is_none()));
        // Lista desligada: o código externo não é escrito em lugar nenhum, nada a avisar.
        p.lista.incluir_ferragens = true;
        p.identificacao.saidas.lista = false;
        assert!(com_codigo(&rodar(&c, &p), "FB007").is_empty());
    }

    #[test]
    fn fb007_confere_tambem_as_ferragens() {
        let mut c = cena();
        ferragem_na_peca(&mut c);
        let mut p = perfil();
        assert!(com_codigo(&rodar(&c, &p), "FB007").is_empty());
        p.identificacao.sistema_codigo_externo = Some("forn".into());
        let r = rodar(&c, &p);
        let ferr: Vec<_> = com_codigo(&r, "FB007")
            .into_iter()
            .filter(|v| v.ferragem == Some(c.item))
            .collect();
        assert_eq!(ferr.len(), 1, "{r:#?}");
        assert!(ferr[0].mensagem.starts_with("A ferragem"));
        assert_eq!(ferr[0].nivel, Nivel::Aviso);
        // Código em branco vale como ausente (a lista cai no nome do catálogo).
        let item = c.item;
        c.projeto
            .transacao("codigo em branco", |tx| {
                tx.alterar(item, |i: &mut ItemFerragem| {
                    i.codigos_externos.insert("forn".into(), "  ".into());
                })
            })
            .unwrap();
        assert!(
            com_codigo(&rodar(&c, &p), "FB007")
                .iter()
                .any(|v| v.ferragem == Some(item))
        );
        c.projeto
            .transacao("codigo", |tx| {
                tx.alterar(item, |i: &mut ItemFerragem| {
                    i.codigos_externos.insert("forn".into(), "F-1".into());
                })
            })
            .unwrap();
        assert!(
            !com_codigo(&rodar(&c, &p), "FB007")
                .iter()
                .any(|v| v.ferragem == Some(item))
        );
    }

    #[test]
    fn fb008_fita_mais_estreita_que_a_chapa() {
        let mut c = cena();
        let chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::todas(Some(c.fita_estreita)));
        let id = c.inserir(chapa);
        let r = rodar(&c, &perfil());
        assert_eq!(com_codigo(&r, "FB008").len(), 1);
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);
        let larga = c.fita1;
        c.alterar_chapa(id, |ch| ch.fitas = Fitas::todas(Some(larga)));
        assert!(com_codigo(&rodar(&c, &perfil()), "FB008").is_empty());
    }

    fn ferragem_na_peca(c: &mut Cena) -> (Id<Chapa>, Id<FerragemAplicada>) {
        let a = c.inserir(c.chapa(1, 700.0, 500.0, 18.0, Fitas::default()));
        let b = c.inserir(c.chapa(2, 700.0, 500.0, 18.0, Fitas::default()));
        let ferragem = c.inserir(FerragemAplicada {
            movel: c.movel,
            item: c.item,
            origem: Origem::Manual,
            chapas: vec![a, b],
            posicao: Medida::ZERO,
            afastamento: None,
            comprimento_nominal: None,
            etiquetas: vec![],
        });
        c.alterar_chapa(a, |ch| {
            ch.usinagens = vec![Usinagem::Furo {
                face: Face::Principal,
                x: med(100.0),
                y: med(100.0),
                diametro: med(15.0),
                profundidade: med(12.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Ferragem(ferragem),
            }];
        });
        (a, ferragem)
    }

    #[test]
    fn fb009_ferragem_nao_conferida_bloqueia_so_usinagem() {
        let mut c = cena();
        ferragem_na_peca(&mut c);
        let r = rodar(&c, &perfil());
        let fb9 = com_codigo(&r, "FB009");
        assert_eq!(fb9.len(), 1);
        assert_eq!(fb9[0].ferragem, Some(c.item));
        assert_eq!(fb9[0].nivel, Nivel::Erro);
        let b = saidas_bloqueadas(&r);
        assert_eq!(b, Saidas::SO_USINAGEM);
        assert!(b.dxf && b.furacao_na_etiqueta);
        assert!(!b.lista && !b.orcamento && !b.etiquetas && !b.plano);
        // Conferida: não dispara.
        let item = c.item;
        c.projeto
            .transacao("conferir", |tx| {
                tx.alterar(item, |i: &mut ItemFerragem| {
                    i.conferido_em = Some(Conferencia {
                        data: "2026-12-04".into(),
                        por: "Felipe".into(),
                    });
                })
            })
            .unwrap();
        let r = rodar(&c, &perfil());
        assert!(com_codigo(&r, "FB009").is_empty());
        assert!(saidas_bloqueadas(&r).e_vazia());
    }

    #[test]
    fn fb010_motor_diferente() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        assert!(com_codigo(&rodar(&c, &perfil()), "FB010").is_empty());
        let movel = c.movel;
        fn com_motor(c: &mut Cena, movel: Id<Movel>, motor: u32) {
            c.projeto
                .transacao("motor", |tx| {
                    tx.alterar(movel, |m: &mut Movel| {
                        if let Some(r) = m.receita.as_mut() {
                            r.motor = motor;
                        }
                    })
                })
                .unwrap();
        }
        // Motor mais novo que o programa: o conselho é atualizar o programa, nunca recalcular.
        com_motor(&mut c, movel, VERSAO_MOTOR + 1);
        let r = rodar(&c, &perfil());
        assert_eq!(com_codigo(&r, "FB010").len(), 1);
        assert_eq!(com_codigo(&r, "FB010")[0].movel, Some(movel));
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);
        let mais_novo = com_codigo(&r, "FB010")[0].mensagem.clone();
        assert!(mais_novo.contains("atualize o programa"), "{mais_novo}");
        assert!(!mais_novo.contains("Recalcule"), "{mais_novo}");
        // Motor mais antigo: recalcular resolve.
        com_motor(&mut c, movel, VERSAO_MOTOR - 1);
        let r = rodar(&c, &perfil());
        let mais_antigo = &com_codigo(&r, "FB010")[0].mensagem;
        assert!(mais_antigo.contains("Recalcule"), "{mais_antigo}");
        assert!(!mais_antigo.contains("atualize"), "{mais_antigo}");
    }

    #[test]
    fn fb011_arredondamento() {
        let mut c = cena();
        let id = peca_simples(&mut c, 700.0, 500.0, 18.0);
        let p = perfil();
        assert!(com_codigo(&rodar(&c, &p), "FB011").is_empty());
        c.alterar_chapa(id, |ch| ch.comprimento = Medida::de_um(700_050));
        let r = rodar(&c, &p);
        assert_eq!(com_codigo(&r, "FB011").len(), 1);
        assert_eq!(com_codigo(&r, "FB011")[0].nivel, Nivel::Aviso);
        let mut tres = perfil();
        tres.medidas.casas_decimais = 3;
        assert!(com_codigo(&rodar(&c, &tres), "FB011").is_empty());
    }

    #[test]
    fn fb012_movel_sem_numero() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        assert!(com_codigo(&rodar(&c, &perfil()), "FB012").is_empty());
        let movel = c.movel;
        c.projeto
            .transacao("zerar", |tx| {
                tx.alterar(movel, |m: &mut Movel| m.numero = 0)
            })
            .unwrap();
        let r = rodar(&c, &perfil());
        assert_eq!(com_codigo(&r, "FB012").len(), 1);
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);
    }

    /// Projeto vindo de fora (arquivo antigo aberto sem numerar): a transação sempre numera, então
    /// só o JSON traz ambiente sem código e chapa sem número.
    #[test]
    fn fb012_ambiente_sem_codigo_e_chapa_sem_numero() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        assert!(com_codigo(&rodar(&c, &perfil()), "FB012").is_empty());
        let sem = |tabela: &str, campo: &str, c: &Cena| -> Projeto {
            let mut json = serde_json::to_value(&c.projeto).unwrap();
            for objeto in json[tabela].as_object_mut().unwrap().values_mut() {
                objeto.as_object_mut().unwrap().remove(campo);
            }
            serde_json::from_value(json).expect("projeto antigo abre")
        };

        let mut velho = cena();
        velho.projeto = sem("ambientes", "codigo", &c);
        let r = rodar(&velho, &perfil());
        let achados = com_codigo(&r, "FB012");
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert!(achados[0].mensagem.contains("ambiente"), "{achados:?}");
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);

        velho.projeto = sem("chapas", "numero", &c);
        let r = rodar(&velho, &perfil());
        let achados = com_codigo(&r, "FB012");
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert!(achados[0].mensagem.contains("sem número"), "{achados:?}");
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);
    }

    #[test]
    fn saidas_bloqueadas_une_so_os_erros() {
        let aviso = Verificacao::nova("FB006", Nivel::Aviso, String::new());
        let usinagem =
            Verificacao::nova("FB009", Nivel::Erro, String::new()).bloqueando(Saidas::SO_USINAGEM);
        assert_eq!(saidas_bloqueadas(&[]), Saidas::NENHUMA);
        assert_eq!(
            saidas_bloqueadas(std::slice::from_ref(&aviso)),
            Saidas::NENHUMA
        );
        assert_eq!(
            saidas_bloqueadas(&[aviso.clone(), usinagem.clone()]),
            Saidas::SO_USINAGEM
        );
        let geral = Verificacao::nova("FB001", Nivel::Erro, String::new());
        assert_eq!(saidas_bloqueadas(&[usinagem, geral]), Saidas::TODAS);
        // Informação com `bloqueia` marcado não conta: só erro bloqueia.
        let info =
            Verificacao::nova("CH099", Nivel::Informacao, String::new()).bloqueando(Saidas::TODAS);
        assert_eq!(saidas_bloqueadas(&[info]), Saidas::NENHUMA);
    }

    #[test]
    fn verificacoes_ch_viram_o_mesmo_relatorio() {
        assert!(verificar_chapas(&Projeto::novo("vazio")).is_empty());
        let mut c = cena();
        // 3000 mm não cabe na chapa inteira de 2750 mm.
        let id = peca_simples(&mut c, 3000.0, 500.0, 18.0);
        let r = verificar_chapas(&c.projeto);
        let ch001 = com_codigo(&r, "CH001");
        assert!(!ch001.is_empty(), "{r:?}");
        assert_eq!(ch001[0].nivel, Nivel::Erro);
        assert_eq!(ch001[0].bloqueia, Saidas::TODAS);
        assert_eq!(ch001[0].chapa, Some(id));
        assert_eq!(saidas_bloqueadas(&r), Saidas::TODAS);
    }

    // ---- FB005, FB013 e FB014: a regra do DXF (`planejar`) vista pelas travas ----

    use crate::perfil::MomentoDaUsinagem;
    use modelo::Ponto2;

    /// Perfil com DXF ligado, máquina que usina as seis faces, faz furo de borda e corta
    /// antes da fita; sem profundidade máxima.
    fn perfil_dxf() -> Perfil {
        let mut p = perfil();
        p.identificacao.saidas.dxf = true;
        p.usinagem.faces_usinadas = vec![
            Face::Principal,
            Face::Verso,
            Face::C1,
            Face::C2,
            Face::L1,
            Face::L2,
        ];
        p.usinagem.aceita_furo_de_borda = true;
        p.usinagem.momento = MomentoDaUsinagem::AntesDaFita;
        p.usinagem.profundidade_maxima = None;
        p
    }

    fn furo_de_borda(face: Face, ao_longo: f64, altura: f64, prof: f64) -> Usinagem {
        Usinagem::Furo {
            face,
            x: med(ao_longo),
            y: med(altura),
            diametro: med(8.0),
            profundidade: med(prof),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }
    }

    fn rasgo(face: Face, de: (f64, f64), ate: (f64, f64)) -> Usinagem {
        Usinagem::Rasgo {
            face,
            de: Ponto2::novo(med(de.0), med(de.1)),
            ate: Ponto2::novo(med(ate.0), med(ate.1)),
            largura: med(6.0),
            profundidade: med(8.0),
            origem: OrigemUsinagem::Manual,
        }
    }

    fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
        Usinagem::Recorte {
            contorno: pontos
                .iter()
                .map(|(x, y)| Ponto2::novo(med(*x), med(*y)))
                .collect(),
            origem: OrigemUsinagem::Manual,
            fita: None,
        }
    }

    /// Chapa de 700 x 500 x 18 com as usinagens; `com_fita` = fita de 1 mm nas quatro bordas.
    fn cena_com(com_fita: bool, usinagens: Vec<Usinagem>) -> Cena {
        let mut c = cena();
        let fitas = if com_fita {
            Fitas::todas(Some(c.fita1))
        } else {
            Fitas::default()
        };
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, fitas);
        chapa.usinagens = usinagens;
        c.inserir(chapa);
        c
    }

    #[test]
    fn fb005_usa_a_profundidade_que_vai_ao_dxf_com_a_sobra_em_l2() {
        // Furo de 30 mm na borda L2, sem fita. A máquina vai até 30: o projeto cabe, mas o DXF
        // leva 30 + 3 de sobra = 33 e a máquina não faz.
        let c = cena_com(false, vec![furo_de_borda(Face::L2, 100.0, 9.0, 30.0)]);
        let mut p = perfil_dxf();
        p.usinagem.profundidade_maxima = Some(med(30.0));
        assert!(com_codigo(&rodar(&c, &p), "FB005").is_empty());
        p.medidas.sobra_esquadrejar = med(3.0);
        let r = rodar(&c, &p);
        let fb005 = com_codigo(&r, "FB005");
        assert_eq!(fb005.len(), 1, "{r:?}");
        assert_eq!(fb005[0].nivel, Nivel::Erro);
        assert_eq!(fb005[0].bloqueia, Saidas::SO_USINAGEM);
        // Na L1 a sobra não entra: 30 cabe.
        let c = cena_com(false, vec![furo_de_borda(Face::L1, 100.0, 9.0, 30.0)]);
        assert!(com_codigo(&rodar(&c, &p), "FB005").is_empty());
    }

    #[test]
    fn fb005_nao_conta_o_que_vai_para_a_bancada() {
        // Furo de borda que a máquina não faz vai para a bancada: a profundidade dele não é do DXF.
        let c = cena_com(false, vec![furo_de_borda(Face::L1, 100.0, 9.0, 40.0)]);
        let mut p = perfil_dxf();
        p.usinagem.profundidade_maxima = Some(med(30.0));
        assert_eq!(com_codigo(&rodar(&c, &p), "FB005").len(), 1);
        p.usinagem.aceita_furo_de_borda = false;
        assert!(com_codigo(&rodar(&c, &p), "FB005").is_empty());
    }

    #[test]
    fn fb013_rasgo_e_rebaixo_de_borda_com_a_face_usinada_avisam_e_nao_sao_bancada() {
        // Caso r5 da revisão: rasgo na face C1 com a C1 usinada. O DXF não o leva e a
        // mensagem não pode dizer que a face não é usinada.
        let c = cena_com(
            false,
            vec![
                rasgo(Face::C1, (10.0, 9.0), (600.0, 9.0)),
                Usinagem::Rebaixo {
                    face: Face::L2,
                    contorno: vec![
                        Ponto2::novo(med(0.0), med(0.0)),
                        Ponto2::novo(med(50.0), med(0.0)),
                        Ponto2::novo(med(50.0), med(20.0)),
                    ],
                    profundidade: med(5.0),
                    origem: OrigemUsinagem::Manual,
                },
            ],
        );
        let r = rodar(&c, &perfil_dxf());
        assert!(com_codigo(&r, "FB006").is_empty(), "{r:?}");
        let fb013 = com_codigo(&r, "FB013");
        assert_eq!(fb013.len(), 1, "{r:?}");
        assert_eq!(fb013[0].nivel, Nivel::Aviso);
        assert!(
            fb013[0].mensagem.contains("rasgo na"),
            "{}",
            fb013[0].mensagem
        );
        assert!(
            fb013[0].mensagem.contains("rebaixo na"),
            "{}",
            fb013[0].mensagem
        );
        assert!(
            !fb013[0].mensagem.contains("não usina"),
            "{}",
            fb013[0].mensagem
        );
        // Aviso nunca bloqueia, mas pede ciência (não aceito).
        assert_eq!(saidas_bloqueadas(&r), Saidas::NENHUMA);
        assert!(!fb013[0].aceito);
        // Sem DXF ligado não há o que avisar.
        let mut sem_dxf = perfil_dxf();
        sem_dxf.identificacao.saidas.dxf = false;
        assert!(com_codigo(&rodar(&c, &sem_dxf), "FB013").is_empty());
    }

    #[test]
    fn fb013_recorte_sem_a_face_principal_usinada_e_furo_que_nao_alcanca_e_geometria_degenerada() {
        let c = cena_com(
            true,
            vec![
                recorte(&[(500.0, 300.0), (600.0, 300.0), (600.0, 400.0)]),
                // Fita de 1 mm na C1 e profundidade de 0,5 mm: o fundo fica fora da peça cortada.
                furo_de_borda(Face::C1, 100.0, 9.0, 0.5),
                rasgo(Face::Principal, (100.0, 100.0), (100.0, 100.0)),
            ],
        );
        let mut p = perfil_dxf();
        p.usinagem.faces_usinadas = vec![Face::C1, Face::Verso];
        let r = rodar(&c, &p);
        let fb013 = com_codigo(&r, "FB013");
        assert_eq!(fb013.len(), 1, "{r:?}");
        let m = &fb013[0].mensagem;
        assert!(m.contains("2 usinagem"), "{m}");
        assert!(m.contains("recorte"), "{m}");
        assert!(m.contains("não alcança"), "{m}");
        // O rasgo sem comprimento vai para a bancada porque a face principal não é usinada.
        assert_eq!(com_codigo(&r, "FB006").len(), 1);
        // Com a face principal usinada, o rasgo degenerado é do FB013.
        let r = rodar(&c, &perfil_dxf());
        let m = &com_codigo(&r, "FB013")[0].mensagem;
        assert!(m.contains("rasgo sem comprimento"), "{m}");
        assert!(!m.contains("recorte"), "{m}");
    }

    #[test]
    fn recorte_que_passa_do_contorno_e_recortado_sem_fb014() {
        // Fita de 1 mm nas quatro bordas: corte 698 x 498. Em coordenadas finais o recorte
        // chega a 700 x 500, que passa 1 mm do contorno de corte (caso r1 da revisão): o plano
        // o recorta pelo contorno, sem erro.
        let c = cena_com(
            true,
            vec![recorte(&[(500.0, 300.0), (700.0, 300.0), (700.0, 500.0)])],
        );
        let r = rodar(&c, &perfil_dxf());
        assert!(com_codigo(&r, "FB014").is_empty(), "{r:?}");
        assert!(com_codigo(&r, "FB013").is_empty(), "{r:?}");
        assert_eq!(saidas_bloqueadas(&r), Saidas::NENHUMA, "{r:?}");
    }

    #[test]
    fn fb014_so_vale_para_furo_e_exige_o_circulo_inteiro_dentro() {
        // Furo de face a 0,5 mm da borda final (L1 tem fita de 1 mm): fica no vão da fita.
        let c = cena_com(true, vec![Cena::furo(0.5, 100.0, 8.0, 10.0)]);
        let r = rodar(&c, &perfil_dxf());
        let fb014 = com_codigo(&r, "FB014");
        assert_eq!(fb014.len(), 1, "{r:?}");
        assert_eq!(fb014[0].nivel, Nivel::Erro);
        assert_eq!(fb014[0].bloqueia, Saidas::SO_USINAGEM);
        assert!(fb014[0].mensagem.contains("furo"), "{}", fb014[0].mensagem);
        assert_eq!(saidas_bloqueadas(&r), Saidas::SO_USINAGEM);
        // Ø35 com o centro a 8 mm da borda de corte (9 do projeto, fita de 1): o centro cabe,
        // mas a parede chega a -9,5 mm.
        let c = cena_com(true, vec![Cena::furo(9.0, 100.0, 35.0, 13.0)]);
        assert_eq!(com_codigo(&rodar(&c, &perfil_dxf()), "FB014").len(), 1);
        // Ø35 com o centro a 20 mm da borda de corte: cabe.
        let c = cena_com(true, vec![Cena::furo(21.0, 100.0, 35.0, 13.0)]);
        assert!(com_codigo(&rodar(&c, &perfil_dxf()), "FB014").is_empty());
        // Sem DXF e sem furos no croqui da etiqueta, nada a avisar; só com etiquetas, vale.
        let c = cena_com(true, vec![Cena::furo(0.5, 100.0, 8.0, 10.0)]);
        let mut sem_dxf = perfil_dxf();
        sem_dxf.identificacao.saidas.dxf = false;
        let mut sem_nada = sem_dxf.clone();
        sem_nada.identificacao.saidas.etiquetas = false;
        assert!(com_codigo(&rodar(&c, &sem_nada), "FB014").is_empty());
        sem_dxf.identificacao.saidas.etiquetas = true;
        sem_dxf.etiquetas.campos.furos = true;
        sem_dxf.etiquetas.campos.croqui = true;
        assert_eq!(com_codigo(&rodar(&c, &sem_dxf), "FB014").len(), 1);
        sem_dxf.etiquetas.campos.croqui = false;
        assert!(com_codigo(&rodar(&c, &sem_dxf), "FB014").is_empty());
    }

    #[test]
    fn fb014_so_com_as_chapas_ligadas_roda_e_bloqueia_as_chapas() {
        // Sem DXF por peça e sem etiquetas, só o DXF por chapa liga o FB014: o furo fora do
        // contorno tem de travar as chapas (sem `chapas` no gatilho ele passaria).
        let c = cena_com(true, vec![Cena::furo(0.5, 100.0, 8.0, 10.0)]);
        let mut p = perfil_dxf();
        p.identificacao.saidas.dxf = false;
        p.identificacao.saidas.etiquetas = false;
        p.identificacao.saidas.chapas = true;
        let r = rodar(&c, &p);
        assert_eq!(com_codigo(&r, "FB014").len(), 1, "{r:?}");
        // Só as saídas de usinagem: lista, orçamento e plano continuam livres.
        assert_eq!(saidas_bloqueadas(&r), Saidas::SO_USINAGEM);
    }

    #[test]
    fn rasgo_e_rebaixo_que_passam_do_contorno_sao_recortados_e_o_que_some_inteiro_vai_ao_fb013() {
        let rebaixo = |pts: &[(f64, f64)]| Usinagem::Rebaixo {
            face: Face::Principal,
            contorno: pts
                .iter()
                .map(|(x, y)| Ponto2::novo(med(*x), med(*y)))
                .collect(),
            profundidade: med(5.0),
            origem: OrigemUsinagem::Manual,
        };
        // Rasgo passante de ponta a ponta do projeto e rebaixo na borda: recortados.
        let c = cena_com(
            true,
            vec![
                rasgo(Face::Principal, (0.0, 100.0), (700.0, 100.0)),
                rebaixo(&[(650.0, 100.0), (700.0, 100.0), (700.0, 200.0)]),
            ],
        );
        let r = rodar(&c, &perfil_dxf());
        assert!(com_codigo(&r, "FB014").is_empty(), "{r:?}");
        assert!(com_codigo(&r, "FB013").is_empty(), "{r:?}");
        // Inteiros na faixa da fita (a 0,5 mm da borda final, o contorno de corte começa em 1)
        // ou fora: o DXF não os leva, é aviso do FB013.
        let c = cena_com(
            true,
            vec![
                rasgo(Face::Principal, (0.0, 0.5), (700.0, 0.5)),
                rebaixo(&[(699.2, 100.0), (699.8, 100.0), (699.8, 200.0)]),
            ],
        );
        let r = rodar(&c, &perfil_dxf());
        assert!(com_codigo(&r, "FB014").is_empty(), "{r:?}");
        let fb013 = com_codigo(&r, "FB013");
        assert_eq!(fb013.len(), 1, "{r:?}");
        assert!(
            fb013[0].mensagem.contains("2 usinagem"),
            "{}",
            fb013[0].mensagem
        );
        assert!(
            fb013[0].mensagem.contains("inteiro fora do contorno"),
            "{}",
            fb013[0].mensagem
        );
        // Dentro do contorno: nada.
        let c = cena_com(
            true,
            vec![
                rasgo(Face::Principal, (10.0, 100.0), (690.0, 100.0)),
                Cena::furo(100.0, 100.0, 8.0, 10.0),
            ],
        );
        assert!(com_codigo(&rodar(&c, &perfil_dxf()), "FB014").is_empty());
    }

    #[test]
    fn fb014_roda_so_com_etiquetas_quando_ha_furo_fora_do_contorno() {
        // Furo de face no vão da fita (ver o caso acima), DXF desligado, só etiquetas.
        let c = cena_com(true, vec![Cena::furo(0.5, 100.0, 8.0, 10.0)]);
        let mut so_etiquetas = perfil_dxf();
        so_etiquetas.identificacao.saidas.dxf = false;
        so_etiquetas.identificacao.saidas.etiquetas = true;
        let r = rodar(&c, &so_etiquetas);
        assert_eq!(com_codigo(&r, "FB014").len(), 1, "{r:?}");
        assert_eq!(saidas_bloqueadas(&r), Saidas::SO_USINAGEM);
        // Furos desligados nas etiquetas (ou croqui desligado): nada a conferir.
        let mut sem_furos = so_etiquetas.clone();
        sem_furos.etiquetas.campos.furos = false;
        assert!(com_codigo(&rodar(&c, &sem_furos), "FB014").is_empty());
        let mut sem_croqui = so_etiquetas.clone();
        sem_croqui.etiquetas.campos.croqui = false;
        assert!(com_codigo(&rodar(&c, &sem_croqui), "FB014").is_empty());
        // Só etiquetas: rasgo fora do contorno não bloqueia (a etiqueta não o desenha).
        let c = cena_com(
            true,
            vec![rasgo(Face::Principal, (0.0, 100.0), (700.0, 100.0))],
        );
        assert!(com_codigo(&rodar(&c, &so_etiquetas), "FB014").is_empty());
    }

    #[test]
    fn fb006_diz_onde_sai_a_bancada_conforme_o_perfil() {
        let mut c = cena();
        let mut chapa = c.chapa(1, 700.0, 500.0, 18.0, Fitas::default());
        chapa.usinagens = vec![rasgo(Face::Verso, (100.0, 100.0), (300.0, 100.0))];
        c.inserir(chapa);
        let mut p = perfil_dxf();
        p.usinagem.faces_usinadas = vec![Face::Principal];
        p.identificacao.saidas.etiquetas = true;
        let r = rodar(&c, &p);
        let m = &com_codigo(&r, "FB006")[0].mensagem;
        assert!(m.contains("só na etiqueta") && m.contains("Bancada"), "{m}");
        p.identificacao.saidas.etiquetas = false;
        let r = rodar(&c, &p);
        let m = &com_codigo(&r, "FB006")[0].mensagem;
        assert!(m.contains("não sai em arquivo nenhum"), "{m}");
        assert!(!m.contains("só na etiqueta"), "{m}");
    }

    #[test]
    fn fb004_nao_conta_o_furo_de_bancada() {
        // Broca de 8 só; furo de borda de Ø8 não importa, mas o de Ø10 em borda que a
        // máquina não faz (bancada) também não: só o que o DXF desenha conta.
        let mut p = perfil_dxf();
        p.usinagem.brocas = vec![med(8.0)];
        p.usinagem.aceita_furo_de_borda = false;
        let mut furo_10 = furo_de_borda(Face::C1, 100.0, 9.0, 20.0);
        if let Usinagem::Furo { diametro, .. } = &mut furo_10 {
            *diametro = med(10.0);
        }
        let c = cena_com(true, vec![furo_10.clone()]);
        let r = rodar(&c, &p);
        assert!(com_codigo(&r, "FB004").is_empty(), "{r:?}");
        // Com a máquina fazendo furo de borda, o Ø10 é desenhado e o FB004 vale.
        p.usinagem.aceita_furo_de_borda = true;
        let c = cena_com(true, vec![furo_10]);
        assert_eq!(com_codigo(&rodar(&c, &p), "FB004").len(), 1);
    }

    /// Perfil de fábrica (com DXF) com a origem escolhida.
    fn perfil_com_origem(canto: Canto, eixo_x: LadoDaPeca) -> Perfil {
        let mut p = perfil();
        p.usinagem.origem = OrigemPeca { canto, eixo_x };
        p
    }

    fn fb018_de(v: &[Verificacao]) -> Vec<&Verificacao> {
        com_codigo(v, "FB018")
    }

    #[test]
    fn fb018_origem_que_espelha_avisa_uma_vez_por_exportacao_e_nao_bloqueia() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        let uma = pecas_do_projeto(&c.projeto, &perfil());
        let mut varias = uma.clone();
        varias.extend(uma.clone());
        varias.extend(uma.clone());
        // Os quatro cantos que espelham (as outras quatro origens só giram): um aviso, três peças.
        let espelhos = [
            (Canto::InferiorDireito, LadoDaPeca::Comprimento),
            (Canto::SuperiorEsquerdo, LadoDaPeca::Comprimento),
            (Canto::InferiorEsquerdo, LadoDaPeca::Largura),
            (Canto::SuperiorDireito, LadoDaPeca::Largura),
        ];
        for (canto, eixo) in espelhos {
            let p = perfil_com_origem(canto, eixo);
            let r = verificar(&c.projeto, &p, &varias);
            let avisos = fb018_de(&r);
            assert_eq!(avisos.len(), 1, "{canto:?} {eixo:?}: {avisos:?}");
            assert_eq!(avisos[0].nivel, Nivel::Aviso);
            assert_eq!(saidas_bloqueadas(&r), Saidas::NENHUMA, "{canto:?} {eixo:?}");
            let texto = &avisos[0].mensagem;
            assert!(texto.contains("espelha"), "{texto}");
            assert!(texto.contains("furos"), "{texto}");
        }
    }

    #[test]
    fn fb018_origem_que_so_gira_nao_avisa() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        // Origem do modelo e o canto oposto na diagonal (girar 180 graus), e os cantos de lado
        // com o eixo que gira 90 graus.
        let giros = [
            (Canto::InferiorEsquerdo, LadoDaPeca::Comprimento),
            (Canto::SuperiorDireito, LadoDaPeca::Comprimento),
            (Canto::InferiorDireito, LadoDaPeca::Largura),
            (Canto::SuperiorEsquerdo, LadoDaPeca::Largura),
        ];
        for (canto, eixo) in giros {
            let p = perfil_com_origem(canto, eixo);
            let r = verificar(&c.projeto, &p, &pecas_do_projeto(&c.projeto, &p));
            assert!(fb018_de(&r).is_empty(), "{canto:?} {eixo:?}");
        }
    }

    #[test]
    fn fb018_sem_dxf_nao_avisa_e_perfis_de_fabrica_nao_espelham() {
        let mut c = cena();
        peca_simples(&mut c, 700.0, 500.0, 18.0);
        let mut sem_dxf = perfil_com_origem(Canto::InferiorDireito, LadoDaPeca::Comprimento);
        sem_dxf.identificacao.saidas.dxf = false;
        let r = verificar(
            &c.projeto,
            &sem_dxf,
            &pecas_do_projeto(&c.projeto, &sem_dxf),
        );
        assert!(fb018_de(&r).is_empty());
        for p in perfis_de_fabrica() {
            let r = verificar(&c.projeto, &p, &pecas_do_projeto(&c.projeto, &p));
            assert!(
                fb018_de(&r).is_empty(),
                "perfil de fábrica {:?}",
                p.identificacao.nome
            );
        }
    }
}
