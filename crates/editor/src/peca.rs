//! O **painel da peça**: o que o painel "Peça selecionada" mostra de uma ou mais chapas geradas
//! pela receita e as regras de medida que gravam o que a pessoa digita como **ajustes** do
//! móvel (`Movel::ajustes`). **Sem tela.** Quem aplica no projeto e põe tudo num passo só de
//! desfazer é a [`Sessao`](crate::Sessao) (`sessao/peca.rs`); aqui estão os dados e as contas,
//! puras.
//!
//! # As medidas em Y
//!
//! O eixo Y do móvel vai da frente para o fundo. As referências são a **caixa do trecho** da
//! peça: o plano da frente é a face da frente das laterais, o do fundo é a face de trás delas
//! (portas e frentes não contam), as dos arquivos gerados **sem nenhum ajuste**. Para a peça:
//!
//! - **Profundidade** = da face da frente à de trás da peça (a **real**, com os ajustes).
//! - **Recuo frontal** = do plano da frente à face da frente da peça.
//! - **Recuo do fundo** = da face de trás da peça ao plano do fundo.
//!
//! Os valores mostrados são os reais: o motor já recua algumas peças (a prateleira do padrão),
//! e o tampo pode passar da frente (recuo negativo, que o painel mostra e não toca).
//!
//! # Como grava
//!
//! Relativo ao **calculado** (a peça gerada sem os ajustes de medida e de deslocamento dela), para
//! que a intenção acompanhe o móvel quando a caixa muda de profundidade:
//!
//! - `Mudanca::Medida { campo, Valor::Somar(delta) }`, em que `campo` é o eixo local da chapa
//!   que cai em Y do móvel (a medida cresce para o **+local**: se o +local aponta para o fundo
//!   a face da frente fica parada, se aponta para a frente a do fundo fica);
//! - `Mudanca::Deslocar { dx, dy, dz }` com o `dy` que põe a face certa no lugar (só se
//!   preciso; o `dx` e o `dz` que a peça já tivesse ficam).
//!
//! Se o resultado volta exatamente ao calculado, os dois são removidos: a peça sai da lista
//! das ajustadas.

use std::collections::BTreeMap;

use chapas::Geracao;
use chapas::geometria::{Aabb, ChapaNoEspaco, Eixo, Orientacao, caixa_envolvente};
use modelo::{
    Ajuste, Alvo, Campo, Chapa, Chave, Id, Material, Medida, Movel, Mudanca, Papel, Receita,
    Transformacao, Valor,
};

use crate::limites::MEDIDA_MINIMA;
use crate::movel::{EdicaoDoMovel, MaterialDoMovel};

/// O texto fixo ao lado da espessura (só leitura: o motor não tem ajuste de espessura solto).
pub const TEXTO_DA_ESPESSURA: &str = "vem do material; troque o material para mudar";

/// O aviso de que a espessura nova de uma peça da estrutura não refaz as vizinhas.
pub const AVISO_DE_ESPESSURA: &str = "as peças vizinhas não acompanham a espessura nova; para \
                                      mudar a caixa toda use o material da caixa no painel do móvel";

/// A legenda da marca de peça ajustada na elevação e no 3D (a dica de quem passa o mouse).
pub const LEGENDA_DA_MARCA: &str = "peça com ajuste manual (veja o painel Peça selecionada)";

/// Um campo de medida do painel da peça, que aceita "72cm" como os outros campos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampoDaPeca {
    /// Da face da frente à de trás da peça. Editar mantém a face de trás parada (o recuo
    /// frontal absorve).
    Profundidade,
    /// Do plano da frente da caixa à face da frente da peça. Editar mantém a face de trás parada.
    RecuoFrontal,
    /// Da face de trás da peça ao plano do fundo da caixa. Editar mantém a face da frente parada.
    RecuoDoFundo,
}

impl CampoDaPeca {
    /// O nome para as frases ("profundidade", "recuo frontal", "recuo do fundo").
    pub const fn nome(self) -> &'static str {
        match self {
            CampoDaPeca::Profundidade => "profundidade",
            CampoDaPeca::RecuoFrontal => "recuo frontal",
            CampoDaPeca::RecuoDoFundo => "recuo do fundo",
        }
    }
}

/// O que o painel pede para aplicar a uma ou a várias peças.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PedidoDoPainel {
    Material(Id<Material>),
    /// O campo e o texto digitado ("72cm", "20").
    Campo(CampoDaPeca, String),
}

/// O valor de um campo nas peças do painel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comum<T> {
    /// Todas as peças a que o campo se aplica têm este valor.
    Igual(T),
    /// As peças a que o campo se aplica têm valores diferentes (o campo fica vazio).
    Diverge,
    /// Nenhuma das peças tem o campo (o painel o oculta ou desabilita).
    NaoSeAplica,
}

impl<T: PartialEq + Copy> Comum<T> {
    /// Um valor por peça (`None` onde o campo não se aplica).
    pub fn de(valores: impl IntoIterator<Item = Option<T>>) -> Self {
        let mut comum: Option<T> = None;
        for v in valores.into_iter().flatten() {
            match comum {
                None => comum = Some(v),
                Some(c) if c == v => {}
                Some(_) => return Comum::Diverge,
            }
        }
        comum.map_or(Comum::NaoSeAplica, Comum::Igual)
    }
}

/// Uma linha da lista "Ajustes nesta peça".
#[derive(Clone, Debug, PartialEq)]
pub struct AjusteNaLista {
    /// A peça a que pertence.
    pub alvo: Chave,
    /// As posições em `Movel::ajustes`: mais de uma quando a linha junta a medida e o
    /// deslocamento da profundidade (desfazer uma sem a outra deixaria a peça no meio).
    pub indices: Vec<usize>,
    /// Os ajustes que estavam nessas posições quando a lista foi montada (um por posição):
    /// "Desfazer este ajuste" só tira se a lista ainda tem exatamente eles.
    pub ajustes: Vec<Ajuste>,
    /// O deslocamento que a linha deixa no lugar ao ser desfeita: o `dx` e o `dz` (ou o `dy`)
    /// que a linha não descreve e que não são dela.
    pub deixar: Option<Mudanca>,
    /// "Material trocado para MDF Branco 18", "Recuada 20 mm na frente (profundidade 20 mm
    /// menor)", "Suprimida"...
    pub frase: String,
}

impl AjusteNaLista {
    /// A edição de "Desfazer este ajuste" desta linha.
    pub fn edicao_de_desfazer(&self) -> EdicaoDoMovel {
        EdicaoDoMovel::RemoverAjustes {
            alvo: self.alvo.clone(),
            esperados: self
                .indices
                .iter()
                .copied()
                .zip(self.ajustes.iter().cloned())
                .collect(),
            deixar: self.deixar.clone(),
        }
    }
}

/// Um ajuste cujo alvo o motor não gera mais.
#[derive(Clone, Debug, PartialEq)]
pub struct AjusteOrfao {
    /// A posição em `Movel::ajustes`.
    pub indice: usize,
    pub alvo: Alvo,
    /// "Suprimida (órfão: chapa «nó 3 / prateleira regulável / 0»)".
    pub frase: String,
}

/// A profundidade e os recuos reais de uma peça, e as referências para editá-los.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MedidasEmY {
    /// O campo da chapa (eixo local) que cai em Y do móvel.
    pub campo: Campo,
    /// A medida cresce para o fundo (+Y)? Se não, cresce para a frente.
    pub cresce_para_o_fundo: bool,
    /// A face da frente (Y menor) e a de trás (Y maior) da peça calculada, sem os ajustes de
    /// medida e de deslocamento dela.
    pub calculada: (Medida, Medida),
    /// As mesmas da peça como está (com os ajustes).
    pub real: (Medida, Medida),
    /// Os planos da frente e do fundo da caixa do trecho.
    pub plano: (Medida, Medida),
}

impl MedidasEmY {
    /// A profundidade real da peça.
    pub fn profundidade(&self) -> Medida {
        self.real.1 - self.real.0
    }

    /// O recuo frontal real (negativo se a peça passa da frente da caixa).
    pub fn recuo_frontal(&self) -> Medida {
        self.real.0 - self.plano.0
    }

    /// O recuo do fundo real (negativo se a peça passa do fundo da caixa).
    pub fn recuo_do_fundo(&self) -> Medida {
        self.plano.1 - self.real.1
    }

    /// A profundidade da caixa (entre os dois planos).
    pub fn profundidade_da_caixa(&self) -> Medida {
        self.plano.1 - self.plano.0
    }

    /// O valor do campo na peça como está.
    pub fn valor(&self, campo: CampoDaPeca) -> Medida {
        match campo {
            CampoDaPeca::Profundidade => self.profundidade(),
            CampoDaPeca::RecuoFrontal => self.recuo_frontal(),
            CampoDaPeca::RecuoDoFundo => self.recuo_do_fundo(),
        }
    }

    /// Lê as medidas em Y de uma peça. `None` se o papel não tem profundidade ajustável, se a
    /// profundidade da chapa é a espessura (peça em pé de lado), ou se não há planos (caixa sem
    /// laterais).
    pub(crate) fn da_peca(
        papel: &Papel,
        calculada: &PecaCalculada,
        real: &Aabb,
        plano: Option<(Medida, Medida)>,
    ) -> Option<Self> {
        if !papel_tem_profundidade(papel) {
            return None;
        }
        let (j, positivo) = calculada.orientacao.local_no_eixo(Eixo::Y);
        let campo = match j {
            0 => Campo::Comprimento,
            1 => Campo::Largura,
            _ => return None,
        };
        Some(MedidasEmY {
            campo,
            cresce_para_o_fundo: positivo,
            calculada: calculada.caixa.faixa(Eixo::Y),
            real: real.faixa(Eixo::Y),
            plano: plano?,
        })
    }

    /// As faces `(frente, fundo)` que o campo `campo` com o valor `valor` deixa na peça, ou a
    /// frase da recusa (a peça não muda). A face que o campo não mexe fica parada:
    /// a de trás para a profundidade e o recuo frontal, a da frente para o recuo do fundo.
    pub fn nova_faixa(
        &self,
        campo: CampoDaPeca,
        valor: Medida,
    ) -> Result<(Medida, Medida), String> {
        let caixa = self.profundidade_da_caixa();
        let (frente, fundo) = match campo {
            CampoDaPeca::Profundidade => (self.real.1 - valor, self.real.1),
            CampoDaPeca::RecuoFrontal => (self.plano.0 + valor, self.real.1),
            CampoDaPeca::RecuoDoFundo => (self.real.0, self.plano.1 - valor),
        };
        let profundidade = fundo - frente;
        if valor.e_negativa() {
            return Err(format!("o {} não pode ser negativo", campo.nome()));
        }
        if campo == CampoDaPeca::Profundidade && valor <= Medida::ZERO {
            return Err("a profundidade da peça precisa ser maior que zero".into());
        }
        // Recuo que a edição cria e deixa a peça fora da caixa (o que já passava antes fica).
        let fora = |novo: Medida, antes: Medida| novo.e_negativa() && novo < antes;
        match campo {
            CampoDaPeca::Profundidade => {
                let novo = frente - self.plano.0;
                if fora(novo, self.recuo_frontal()) {
                    return Err(format!(
                        "a profundidade de {valor} com o recuo do fundo de {} passa da \
                         profundidade da caixa ({caixa}); a peça sairia da caixa pela frente",
                        self.recuo_do_fundo()
                    ));
                }
            }
            CampoDaPeca::RecuoFrontal | CampoDaPeca::RecuoDoFundo => {
                if profundidade <= Medida::ZERO {
                    return Err(format!(
                        "o recuo frontal de {} somado ao recuo do fundo de {} passa a \
                         profundidade da caixa ({caixa}); a peça ficaria sem profundidade",
                        frente - self.plano.0,
                        self.plano.1 - fundo
                    ));
                }
            }
        }
        if profundidade < MEDIDA_MINIMA {
            return Err(format!(
                "a profundidade da peça ficaria com {profundidade}; o mínimo é {MEDIDA_MINIMA}"
            ));
        }
        Ok((frente, fundo))
    }

    /// O `(delta, dy)` que levam a peça calculada às faces `(frente, fundo)`: o `delta` vai em
    /// `Medida::Somar` no campo, o `dy` em `Deslocar`. `None` onde é zero (nada a gravar).
    pub fn mudancas_para(&self, frente: Medida, fundo: Medida) -> (Option<Medida>, Option<Medida>) {
        let delta = (fundo - frente) - (self.calculada.1 - self.calculada.0);
        let dy = if self.cresce_para_o_fundo {
            frente - self.calculada.0
        } else {
            fundo - self.calculada.1
        };
        (
            (delta != Medida::ZERO).then_some(delta),
            (dy != Medida::ZERO).then_some(dy),
        )
    }
}

/// O papel tem profundidade para ajustar pelo painel (a peça da caixa que se estende em Y).
/// Frentes, portas, fundo, as peças da gaveta, rodapé, tamponamento e fechamento não têm.
pub fn papel_tem_profundidade(p: &Papel) -> bool {
    matches!(
        p,
        Papel::LateralEsquerda
            | Papel::LateralDireita
            | Papel::Base
            | Papel::Tampo
            | Papel::TravessaFrontal
            | Papel::TravessaTraseira
            | Papel::Divisoria
            | Papel::PrateleiraFixa
            | Papel::PrateleiraRegulavel
    )
}

/// Por que a peça do papel `p` não tem os campos de profundidade e recuo (a dica do campo
/// oculto ou desabilitado).
pub fn motivo_sem_profundidade(p: &Papel) -> &'static str {
    match p {
        Papel::Porta
        | Papel::PortaCorrer
        | Papel::FrenteGaveta
        | Papel::FrenteFixa
        | Papel::Regua => {
            "frentes, portas e réguas não têm profundidade para ajustar (a espessura vem do material)"
        }
        Papel::Fundo => "o fundo é uma chapa fina: a profundidade dele é a espessura do material",
        Papel::LateralGaveta
        | Papel::ContrafrenteGaveta
        | Papel::TraseiraGaveta
        | Papel::FundoGaveta => "as peças da gaveta seguem a corrediça: não têm recuo para ajustar",
        _ => "esta peça não tem uma medida ao longo da profundidade do móvel para ajustar",
    }
}

/// As peças da estrutura: trocar a espessura delas não refaz as vizinhas.
pub fn papel_e_da_estrutura(p: &Papel) -> bool {
    matches!(
        p,
        Papel::LateralEsquerda
            | Papel::LateralDireita
            | Papel::ReforcoDeCanto
            | Papel::Divisoria
            | Papel::Base
            | Papel::Tampo
            | Papel::TravessaFrontal
            | Papel::TravessaTraseira
            | Papel::PrateleiraFixa
    )
}

/// O nome legível da peça: o papel, mais o número e o nó quando há várias do mesmo papel, e a
/// letra do trecho quando o móvel tem mais de um.
pub fn nome_da_peca(chave: &Chave, trechos: usize) -> String {
    // O arremate se nomeia pelo lado (o `indice` é `lado * 2`, o retorno é o ímpar), sem o nó:
    // "Arremate esquerdo" e "Retorno do arremate esquerdo".
    let lado_do_arremate = if chave.papel == Papel::Fechamento {
        modelo::LadoDoArremate::de_indice(usize::from(chave.indice / 2))
    } else {
        None
    };
    if let Some(lado) = lado_do_arremate {
        let mut nome = if chave.indice.is_multiple_of(2) {
            format!("Arremate {}", lado.descricao())
        } else {
            format!("Retorno do arremate {}", lado.descricao())
        };
        if trechos > 1 {
            nome.push_str(&format!(
                " — trecho {}",
                modelo::nome_do_trecho(usize::from(chave.trecho))
            ));
        }
        return nome;
    }
    // O tamponamento se nomeia pelo lado (o `indice`), sem o nó: "Tamponamento esquerdo".
    if chave.papel == Papel::Tamponamento {
        let mut nome = match modelo::LadoDoTamponamento::de_indice(usize::from(chave.indice)) {
            Some(lado) => format!("Tamponamento {}", lado.descricao()),
            None => "Tamponamento".to_owned(),
        };
        if trechos > 1 {
            nome.push_str(&format!(
                " — trecho {}",
                modelo::nome_do_trecho(usize::from(chave.trecho))
            ));
        }
        return nome;
    }
    let unica = matches!(
        chave.papel,
        Papel::LateralEsquerda
            | Papel::LateralDireita
            | Papel::ReforcoDeCanto
            | Papel::Base
            | Papel::Tampo
            | Papel::TravessaFrontal
            | Papel::TravessaTraseira
            | Papel::Fundo
            | Papel::Rodape
    );
    let mut nome = if unica && chave.indice == 0 {
        chave.papel.descricao().to_owned()
    } else {
        format!(
            "{} {} (nó {})",
            chave.papel.descricao(),
            u32::from(chave.indice) + 1,
            chave.no
        )
    };
    if trechos > 1 {
        nome.push_str(&format!(
            " — trecho {}",
            modelo::nome_do_trecho(usize::from(chave.trecho))
        ));
    }
    nome
}

/// Lê o que se digitou num campo de medida do painel: aceita "72cm", arredonda a 0,1 mm (a do
/// motor). Só os recuos aceitam zero.
pub(crate) fn ler_campo(campo: CampoDaPeca, texto: &str) -> Result<Medida, crate::ErroEdicao> {
    use crate::{ErroEdicao, ErroMedida, ler_posicao};
    let mm = ler_posicao(texto).map_err(ErroEdicao::MedidaDigitada)?;
    if campo == CampoDaPeca::Profundidade && mm <= 0.0 {
        return Err(ErroEdicao::MedidaDigitada(ErroMedida::NaoPositiva));
    }
    if mm < 0.0 {
        return Err(ErroEdicao::DaPeca(format!(
            "o {} não pode ser negativo: a peça sairia da caixa",
            campo.nome()
        )));
    }
    Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or(ErroEdicao::MedidaDigitada(ErroMedida::Invalida))
}

// ------------------------------------------------------------------ o calculado do móvel

/// Uma peça como a receita a gera, sem nenhum ajuste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PecaCalculada {
    pub caixa: Aabb,
    pub orientacao: Orientacao,
    pub material: Id<Material>,
    pub espessura: Medida,
}

/// O que o painel da peça precisa do motor, por móvel: as peças como a receita as gera (sem
/// ajustes), os planos da frente e do fundo por trecho, e as posições dos ajustes órfãos.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CalculadoDoMovel {
    pub pecas: BTreeMap<Chave, PecaCalculada>,
    /// Por trecho: `(plano da frente, plano do fundo)`, das laterais.
    pub planos: BTreeMap<u8, (Medida, Medida)>,
    /// Por trecho: a transformação que leva o sistema reto dele ao móvel (ver
    /// [`chapa_no_sistema_do_trecho`]).
    pub transformacoes: BTreeMap<u8, Transformacao>,
    pub orfaos: Vec<usize>,
}

impl CalculadoDoMovel {
    /// `pura` é a geração **sem ajustes**; `orfaos` vêm da geração com os ajustes do móvel.
    pub fn novo(pura: &Geracao, orfaos: Vec<usize>, receita: &Receita) -> Self {
        // Tudo aqui (caixas, planos, orientação) é medido no sistema RETO de cada trecho: é o do
        // painel, e os ajustes (Deslocar, Medida) são nesse sistema também.
        let transformacoes: BTreeMap<u8, Transformacao> = (0..receita.trechos.len())
            .filter_map(|i| {
                let k = u8::try_from(i).ok()?;
                Some((k, receita.transformacao_do_trecho(i)))
            })
            .collect();
        let mut pecas = BTreeMap::new();
        let mut planos: BTreeMap<u8, (Medida, Medida)> = BTreeMap::new();
        for g in &pura.chapas {
            let Some(chave) = g.chapa.chave() else {
                continue;
            };
            let do_trecho = transformacoes
                .get(&chave.trecho)
                .copied()
                .unwrap_or_else(Transformacao::identidade);
            let reta = chapa_no_sistema_do_trecho(&g.chapa, &do_trecho);
            let Ok(no_espaco) = ChapaNoEspaco::de_chapa(&reta) else {
                continue;
            };
            let caixa = no_espaco.caixa();
            if matches!(
                chave.papel,
                Papel::LateralEsquerda | Papel::LateralDireita | Papel::ReforcoDeCanto
            ) {
                let (frente, fundo) = caixa.faixa(Eixo::Y);
                planos
                    .entry(chave.trecho)
                    .and_modify(|p| *p = (p.0.min(frente), p.1.max(fundo)))
                    .or_insert((frente, fundo));
            }
            pecas.insert(
                chave.clone(),
                PecaCalculada {
                    caixa,
                    orientacao: no_espaco.orientacao,
                    material: g.chapa.material,
                    espessura: g.chapa.espessura,
                },
            );
        }
        CalculadoDoMovel {
            pecas,
            planos,
            transformacoes,
            orfaos,
        }
    }

    /// As medidas em Y da chapa `chapa` do projeto, se ela as tem.
    pub fn medidas_em_y(&self, chave: &Chave, chapa: &Chapa) -> Option<MedidasEmY> {
        let calculada = self.pecas.get(chave)?;
        let do_trecho = self
            .transformacoes
            .get(&chave.trecho)
            .copied()
            .unwrap_or_else(Transformacao::identidade);
        let real = caixa_envolvente(&chapa_no_sistema_do_trecho(chapa, &do_trecho)).ok()?;
        MedidasEmY::da_peca(
            &chave.papel,
            calculada,
            &real,
            self.planos.get(&chave.trecho).copied(),
        )
    }
}

/// A chapa no sistema RETO do trecho dela: é nele que o painel mede a peça e que estão os planos
/// das laterais. Um trecho girado no móvel (o B de um L) só mede a profundidade certa assim. Sem
/// giro (a identidade) a chapa sai como está.
pub(crate) fn chapa_no_sistema_do_trecho(chapa: &Chapa, do_trecho: &Transformacao) -> Chapa {
    let mut reta = chapa.clone();
    if *do_trecho != Transformacao::identidade() {
        reta.posicao = do_trecho.inversa().compor(&chapa.posicao);
    }
    reta
}

// ------------------------------------------------------------------ frases

/// A frase de uma mudança, sem saber para onde a peça está virada. `campo_y` é o campo que cai
/// em Y (se a peça tem profundidade), que a frase chama de "profundidade".
pub(crate) fn frase_da_mudanca(
    m: &Mudanca,
    campo_y: Option<Campo>,
    nome_do_material: &dyn Fn(Id<Material>) -> String,
) -> String {
    let nome_do_campo = |c: Campo| {
        if campo_y == Some(c) {
            "Profundidade"
        } else {
            match c {
                Campo::Comprimento => "Comprimento",
                Campo::Largura => "Largura",
            }
        }
    };
    match m {
        Mudanca::Material(id) => format!("Material trocado para {}", nome_do_material(*id)),
        Mudanca::Veio(v) => format!("Veio mudado ({v:?})"),
        Mudanca::Fita { borda, fita } => match fita {
            Some(f) => format!(
                "Fita da borda {borda:?} trocada para {}",
                nome_do_material(*f)
            ),
            None => format!("Borda {borda:?} sem fita"),
        },
        Mudanca::Medida { campo, valor } => match valor {
            Valor::Somar(d) if d.e_negativa() => {
                format!("{} {} menor", nome_do_campo(*campo), d.abs())
            }
            Valor::Somar(d) => format!("{} {d} maior", nome_do_campo(*campo)),
            Valor::Fixar(v) => format!("{} fixado em {v}", nome_do_campo(*campo)),
        },
        Mudanca::Deslocar { dx, dy, dz } => {
            let partes: Vec<String> = [("X", dx), ("Y", dy), ("Z", dz)]
                .into_iter()
                .filter(|(_, d)| **d != Medida::ZERO)
                .map(|(eixo, d)| format!("{d} em {eixo}"))
                .collect();
            if partes.is_empty() {
                "Deslocamento zero".to_owned()
            } else {
                format!("Deslocada {}", partes.join(", "))
            }
        }
        Mudanca::Suprimir => "Suprimida".to_owned(),
        Mudanca::UsinagemExtra(_) => "Usinagem extra acrescentada".to_owned(),
        Mudanca::TrocarItem(_) => "Item de ferragem trocado".to_owned(),
        Mudanca::Reposicionar(p) => format!("Reposicionada para {p}"),
        Mudanca::Nota(t) => format!("Nota: {t}"),
    }
}

/// A frase do que a medida e o deslocamento da profundidade fizeram juntos, pelo movimento das
/// duas faces: "Recuada 20 mm na frente (profundidade 20 mm menor)".
fn frase_da_profundidade(y: &MedidasEmY, delta: Medida, dy: Medida) -> String {
    // Quanto cada face andou em relação à calculada (+ = para o fundo).
    let (da_frente, do_fundo) = if y.cresce_para_o_fundo {
        (dy, dy + delta)
    } else {
        (dy - delta, dy)
    };
    let mut partes = Vec::new();
    if da_frente != Medida::ZERO {
        partes.push(if da_frente > Medida::ZERO {
            format!("recuada {da_frente} na frente")
        } else {
            format!("avançada {} na frente", da_frente.abs())
        });
    }
    if do_fundo != Medida::ZERO {
        partes.push(if do_fundo < Medida::ZERO {
            format!("recuada {} no fundo", do_fundo.abs())
        } else {
            format!("avançada {do_fundo} no fundo")
        });
    }
    let mudou = do_fundo - da_frente;
    let sufixo = match mudou {
        m if m > Medida::ZERO => format!(" (profundidade {m} maior)"),
        m if m < Medida::ZERO => format!(" (profundidade {} menor)", m.abs()),
        _ => String::new(),
    };
    if partes.is_empty() {
        return "Profundidade e recuos sem mudança".to_owned();
    }
    crate::edicao_movel::capitalizada(&format!("{}{sufixo}", partes.join(" e ")))
}

/// A lista "Ajustes nesta peça": uma linha por ajuste da chapa `alvo`, com a medida e **todo**
/// deslocamento com `dy` (quando a peça tem `y`) juntos numa só, a da profundidade. O `dx` e o
/// `dz` desses deslocamentos viram uma linha própria ("Deslocada 5 mm em X"); desfazer uma
/// linha deixa no lugar o que é da outra.
pub(crate) fn lista_de_ajustes(
    alvo: &Chave,
    ajustes: &[Ajuste],
    y: Option<&MedidasEmY>,
    nome_do_material: &dyn Fn(Id<Material>) -> String,
) -> Vec<AjusteNaLista> {
    let a = Alvo::Chapa(alvo.clone());
    let campo_y = y.map(|y| y.campo);
    let mut linhas = Vec::new();
    let mut grupo: Vec<usize> = Vec::new();
    // Os deslocamentos com `dy` (dentro do grupo) e o que somam.
    let mut deslocamentos: Vec<usize> = Vec::new();
    let (mut delta, mut dx, mut dy, mut dz) =
        (Medida::ZERO, Medida::ZERO, Medida::ZERO, Medida::ZERO);
    for (i, aj) in ajustes.iter().enumerate().filter(|(_, x)| x.alvo == a) {
        let agrupa = match (&aj.mudanca, y) {
            (
                Mudanca::Medida {
                    campo,
                    valor: Valor::Somar(d),
                },
                Some(y),
            ) if *campo == y.campo => {
                delta += *d;
                true
            }
            (
                Mudanca::Deslocar {
                    dx: x,
                    dy: d,
                    dz: z,
                },
                Some(_),
            ) if *d != Medida::ZERO => {
                dx += *x;
                dy += *d;
                dz += *z;
                deslocamentos.push(i);
                true
            }
            _ => false,
        };
        if agrupa {
            grupo.push(i);
        } else {
            linhas.push(AjusteNaLista {
                alvo: alvo.clone(),
                indices: vec![i],
                ajustes: vec![aj.clone()],
                deixar: None,
                frase: frase_da_mudanca(&aj.mudanca, campo_y, nome_do_material),
            });
        }
    }
    let da_posicao = |indices: &[usize]| -> Vec<Ajuste> {
        indices.iter().map(|i| ajustes[*i].clone()).collect()
    };
    if let (false, Some(y)) = (grupo.is_empty(), y) {
        let sobra_em_xz = Mudanca::Deslocar {
            dx,
            dy: Medida::ZERO,
            dz,
        };
        let tem_xz = dx != Medida::ZERO || dz != Medida::ZERO;
        if tem_xz {
            // O dx e o dz do deslocamento: uma linha própria, que deixa o dy no lugar.
            linhas.push(AjusteNaLista {
                alvo: alvo.clone(),
                ajustes: da_posicao(&deslocamentos),
                indices: deslocamentos.clone(),
                deixar: Some(Mudanca::Deslocar {
                    dx: Medida::ZERO,
                    dy,
                    dz: Medida::ZERO,
                }),
                frase: frase_da_mudanca(&sobra_em_xz, campo_y, nome_do_material),
            });
        }
        linhas.push(AjusteNaLista {
            alvo: alvo.clone(),
            ajustes: da_posicao(&grupo),
            indices: grupo,
            // Desfazer a profundidade não leva junto o dx e o dz da peça.
            deixar: tem_xz.then_some(sobra_em_xz),
            frase: frase_da_profundidade(y, delta, dy),
        });
    }
    linhas.sort_by_key(|l| l.indices[0]);
    linhas
}

// ------------------------------------------------------------------ o que o painel mostra

/// Uma chapa selecionada, gerada pela receita, como o painel a lê.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaDoPainel {
    pub chapa: Id<Chapa>,
    pub chave: Chave,
    /// "Lateral esquerda", "Prateleira regulável 2 (nó 5) — trecho B".
    pub nome: String,
    pub comprimento: Medida,
    pub largura: Medida,
    pub espessura: Medida,
    pub material: Id<Material>,
    pub nome_do_material: String,
    /// O material que a receita dá à peça (sem o ajuste de material).
    pub material_calculado: Option<Id<Material>>,
    /// A profundidade e os recuos reais; `None` quando a peça não tem (ver
    /// [`PecaDoPainel::motivo_sem_profundidade`]).
    pub em_y: Option<MedidasEmY>,
    /// Por que a peça não tem os campos de profundidade (a dica do campo oculto).
    pub motivo_sem_profundidade: Option<&'static str>,
    /// Os ajustes dela, em frases, cada um com as posições para desfazer.
    pub ajustes: Vec<AjusteNaLista>,
    /// A espessura da peça não é a calculada e ela é da estrutura: as vizinhas não acompanham.
    pub aviso_de_espessura: Option<&'static str>,
}

/// Tudo o que o painel "Peça selecionada" mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDaPeca {
    pub movel: Id<Movel>,
    /// As chapas selecionadas geradas pela receita do móvel, em ordem de id (a seleção não
    /// guarda a ordem de escolha). A primeira é a **principal**: a dos campos quando há uma só,
    /// e a que dá o aviso de espessura; os botões agem em todas.
    pub pecas: Vec<PecaDoPainel>,
    /// Quantas chapas selecionadas não são geradas pela receita (manuais): o painel não as
    /// edita.
    pub fora_da_receita: usize,
    /// O nome da peça, ou "N peças" quando são várias.
    pub titulo: String,
    pub material: Comum<Id<Material>>,
    pub espessura: Comum<Medida>,
    pub profundidade: Comum<Medida>,
    pub recuo_frontal: Comum<Medida>,
    pub recuo_do_fundo: Comum<Medida>,
    /// As chapas do catálogo do projeto, para a lista de materiais, em ordem de nome.
    pub materiais: Vec<MaterialDoMovel>,
    /// O material na área de transferência da sessão, se há (para o botão "Colar material").
    pub material_copiado: Option<MaterialDoMovel>,
    /// O aviso de espessura da principal ([`AVISO_DE_ESPESSURA`]).
    pub aviso_de_espessura: Option<&'static str>,
    /// Há ajuste em alguma das peças (habilita "Voltar ao calculado").
    pub tem_ajuste: bool,
}

impl PainelDaPeca {
    /// A peça principal: a de menor id das selecionadas (não é a primeira que a pessoa
    /// escolheu).
    pub fn principal(&self) -> &PecaDoPainel {
        &self.pecas[0]
    }

    /// Quantas peças da receita estão selecionadas.
    pub fn quantas(&self) -> usize {
        self.pecas.len()
    }

    /// O texto do botão "Aplicar às selecionadas (N)".
    pub fn texto_de_aplicar_as_selecionadas(&self) -> String {
        format!("Aplicar às selecionadas ({})", self.quantas())
    }

    /// A lista "Ajustes nesta peça": a da principal quando há uma peça só; com várias, vazia
    /// (cada peça tem a sua; o painel oferece "Voltar ao calculado" das selecionadas).
    pub fn ajustes(&self) -> &[AjusteNaLista] {
        if self.pecas.len() == 1 {
            &self.pecas[0].ajustes
        } else {
            &[]
        }
    }
}

/// O resultado de aplicar um pedido do painel a uma ou a várias peças.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultadoDaPeca {
    /// O que o recálculo mudou (vazio se nada foi gravado).
    pub resultado: crate::ResultadoDaEdicao,
    /// Se algum ajuste foi gravado (um passo de desfazer). Falso quando a peça já estava assim.
    pub mudou: bool,
    /// Quantas peças o pedido atingiu (inclusive as que já estavam assim).
    pub aplicadas: usize,
    /// Quantas peças o pedido não se aplica (ficaram como estavam).
    pub puladas: usize,
    /// A frase para a pessoa: as peças puladas e o aviso de espessura. Também vai para a
    /// mensagem da sessão.
    pub aviso: Option<String>,
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    /// Uma peça de profundidade 500 numa caixa de 0..500, com a medida local crescendo para o
    /// fundo ou para a frente.
    fn y(cresce_para_o_fundo: bool, frente: i32, fundo: i32) -> MedidasEmY {
        MedidasEmY {
            campo: Campo::Largura,
            cresce_para_o_fundo,
            calculada: (mm(frente), mm(fundo)),
            real: (mm(frente), mm(fundo)),
            plano: (mm(0), mm(500)),
        }
    }

    #[test]
    fn recuos_e_profundidade_reais() {
        let m = y(true, 20, 480);
        assert_eq!(m.profundidade(), mm(460));
        assert_eq!(m.recuo_frontal(), mm(20));
        assert_eq!(m.recuo_do_fundo(), mm(20));
        assert_eq!(m.profundidade_da_caixa(), mm(500));
    }

    #[test]
    fn profundidade_segura_o_fundo_e_a_frente_anda() {
        let m = y(true, 0, 500);
        let (frente, fundo) = m.nova_faixa(CampoDaPeca::Profundidade, mm(480)).unwrap();
        assert_eq!((frente, fundo), (mm(20), mm(500)));
        // Cresce para o fundo: a frente calculada fica; o fundo anda delta -20 e depois dy +20.
        assert_eq!(
            m.mudancas_para(frente, fundo),
            (Some(mm(-20)), Some(mm(20)))
        );
        // Cresce para a frente: o fundo calculado fica e só a medida muda.
        let m = y(false, 0, 500);
        assert_eq!(m.mudancas_para(frente, fundo), (Some(mm(-20)), None));
    }

    #[test]
    fn recuo_do_fundo_segura_a_frente() {
        let m = y(true, 0, 500);
        let (frente, fundo) = m.nova_faixa(CampoDaPeca::RecuoDoFundo, mm(20)).unwrap();
        assert_eq!((frente, fundo), (mm(0), mm(480)));
        assert_eq!(m.mudancas_para(frente, fundo), (Some(mm(-20)), None));
        let m = y(false, 0, 500);
        assert_eq!(
            m.mudancas_para(frente, fundo),
            (Some(mm(-20)), Some(mm(-20)))
        );
    }

    #[test]
    fn voltar_ao_calculado_nao_grava_nada() {
        let m = y(true, 20, 480);
        let (frente, fundo) = m.nova_faixa(CampoDaPeca::RecuoFrontal, mm(20)).unwrap();
        assert_eq!(m.mudancas_para(frente, fundo), (None, None));
    }

    #[test]
    fn recusas_das_medidas_em_y() {
        let m = y(true, 0, 500);
        // Mais fundo que a caixa: a frente sairia dela.
        assert!(m.nova_faixa(CampoDaPeca::Profundidade, mm(600)).is_err());
        // Recuos que somados passam a caixa.
        let m2 = y(true, 0, 400);
        let e = m2
            .nova_faixa(CampoDaPeca::RecuoFrontal, mm(450))
            .unwrap_err();
        assert!(e.contains("passa a profundidade da caixa"), "{e}");
        // Mínimo de 50 mm.
        let e = m.nova_faixa(CampoDaPeca::Profundidade, mm(40)).unwrap_err();
        assert!(e.contains("o mínimo é"), "{e}");
        // Zero na profundidade.
        assert!(
            m.nova_faixa(CampoDaPeca::Profundidade, Medida::ZERO)
                .is_err()
        );
        // Zero no recuo é aceito (volta ao plano).
        assert!(
            m2.nova_faixa(CampoDaPeca::RecuoFrontal, Medida::ZERO)
                .is_ok()
        );
    }

    #[test]
    fn peca_que_ja_passa_da_frente_nao_e_recusada_por_isso() {
        // Tampo com beiral de 20 mm na frente: recuo frontal -20.
        let m = MedidasEmY {
            real: (mm(-20), mm(500)),
            calculada: (mm(-20), mm(500)),
            ..y(true, 0, 500)
        };
        assert_eq!(m.recuo_frontal(), mm(-20));
        // Mexer no recuo do fundo segura a frente onde está (negativa) sem recusar.
        let (frente, fundo) = m.nova_faixa(CampoDaPeca::RecuoDoFundo, mm(10)).unwrap();
        assert_eq!((frente, fundo), (mm(-20), mm(490)));
        // Aumentar a profundidade mais para a frente seria piorar: recusado.
        assert!(m.nova_faixa(CampoDaPeca::Profundidade, mm(530)).is_err());
    }

    #[test]
    fn comum_resume_os_valores() {
        assert_eq!(Comum::de([Some(1), Some(1)]), Comum::Igual(1));
        assert_eq!(Comum::de([Some(1), None, Some(1)]), Comum::Igual(1));
        assert_eq!(Comum::de([Some(1), Some(2)]), Comum::Diverge);
        assert_eq!(Comum::<i32>::de([None, None]), Comum::NaoSeAplica);
    }

    #[test]
    fn frases_do_recuo_e_da_profundidade() {
        let m = y(true, 0, 500);
        let f = frase_da_profundidade(&m, mm(-20), mm(20));
        assert_eq!(f, "Recuada 20 mm na frente (profundidade 20 mm menor)");
        let f = frase_da_profundidade(&m, mm(-20), mm(0));
        assert_eq!(f, "Recuada 20 mm no fundo (profundidade 20 mm menor)");
    }

    #[test]
    fn conta_no_recuo_da_peca() {
        let recuo = CampoDaPeca::RecuoFrontal;
        let erro = ler_campo(recuo, "18 - 50").unwrap_err();
        assert!(erro.to_string().contains("não pode ser negativo"));
        for texto in ["18 - 18", "-18 + 18", "-0"] {
            assert_eq!(ler_campo(recuo, texto).unwrap(), Medida::ZERO);
        }
        for texto in ["18 - 18", "18 - 50"] {
            assert!(matches!(
                ler_campo(CampoDaPeca::Profundidade, texto),
                Err(crate::ErroEdicao::MedidaDigitada(
                    crate::ErroMedida::NaoPositiva
                ))
            ));
        }
    }

    #[test]
    fn ler_campo_aceita_zero_so_no_recuo() {
        assert_eq!(
            ler_campo(CampoDaPeca::RecuoFrontal, "0").unwrap(),
            Medida::ZERO
        );
        assert_eq!(
            ler_campo(CampoDaPeca::Profundidade, "72cm").unwrap(),
            mm(720)
        );
        assert!(ler_campo(CampoDaPeca::Profundidade, "0").is_err());
        assert!(ler_campo(CampoDaPeca::RecuoDoFundo, "-5").is_err());
        assert!(ler_campo(CampoDaPeca::RecuoDoFundo, "abc").is_err());
    }
}
