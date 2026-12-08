//! Portas de correr com trilho (a frente `Correr`): montagem **interna** (entre as laterais, com o
//! trilho entre o tampo e a base do vão) ou **externa** (na frente da caixa, com o trilho na parte
//! do tampo e da base que avança para a frente; ver "Montagem por fora" abaixo).
//!
//! Tudo aqui é **proposta do programador, a conferir com a ficha técnica do trilho e com a
//! marcenaria**: as medidas do trilho vêm do item do catálogo ([`RegraTrilho`]) e as folgas, do
//! padrão do móvel ([`PadraoCorrer`](modelo::PadraoCorrer)); nada está fixo no código, salvo as
//! duas medidas mínimas abaixo.
//!
//! # Vão das portas
//!
//! A frente de correr precisa cobrir **exatamente os vãos-folha de um vão** (ou o próprio vão):
//! o "vão das portas" é o menor vão que contém todos os que ela cobre. Se a frente cobre só
//! parte dos vãos de um vão dividido, a pendência [`FrenteInvalida`](CodigoPendencia) diz
//! quais faltam e nada é gerado.
//!
//! # Recuo do interior
//!
//! Com o trilho do catálogo, o vão das portas e tudo o que há dentro dele (divisórias,
//! prateleiras, gaveteiros) começam a `y0 = max(y0 do vão, recuo_frontal + largura +
//! folga_interior)` a partir da frente da caixa (a prateleira com recuo próprio maior mantém o
//! dela). As frentes de gaveta de um gaveteiro dentro do vão ficam atrás do trilho, como as de
//! uma frente embutida. Sem trilho utilizável (item ausente, de outra regra, ou nenhum) o
//! interior **não** recua e há pendência.
//!
//! # Folhas
//!
//! - X: da face da esquerda do vão mais a `folga_lateral` à da direita menos a `folga_lateral`
//!   (`util`). As larguras somam `util + (n − 1) · sobreposicao_folhas`, divididas por
//!   [`dividir`] pelos `larguras` (fixa e proporcional); a folha `i` começa em
//!   `x0 + soma das larguras anteriores − i · sobreposicao_folhas`, de modo que a última
//!   termina na face da direita (menos a folga).
//! - Z: altura livre do vão (da face de cima da peça de baixo à face de baixo da de cima) menos
//!   `desconto_altura` do trilho, **centrada** na altura livre (sobra metade embaixo para as
//!   roldanas e metade em cima para a guia: proposta; o trilho real pode pedir outra divisão).
//! - Y: a folha `i` corre no plano `i % planos` (o 0 é o de **trás**), centrada no eixo do plano
//!   ([`RegraTrilho::eixos_dos_planos`]), com a espessura do material das frentes. Sem trilho
//!   utilizável as folhas usam os planos do trilho de valores iniciais (só para ter onde ficar).
//! - Peça: [`Papel::PortaCorrer`], chave `(trecho, nó da frente, PortaCorrer, i)`, fita e veio
//!   como as portas.
//! - Puxador (um por folha, o da frente): no canto de fora, que não se sobrepõe à vizinha: as
//!   folhas da metade esquerda no canto esquerdo e as outras no direito.
//! - Roldanas: uma ferragem sem usinagem por folha. Trilho: duas ferragens (superior na peça de
//!   cima do vão e inferior na de baixo), cada uma com o comprimento da largura livre do vão
//!   menos o `comprimento_desconto` e a regra de fixação do catálogo.
//!
//! # Pendências
//!
//! Frente de correr sem dados; vão que a frente não cobre direito; montagem externa em vão que
//! não vai da base ao tampo; trilho ausente, de outra regra ou sem peça de cima ou de baixo para recebê-lo
//! (travessas no lugar do tampo também não servem); folha estreita demais (menos de
//! [`LARGURA_MINIMA_DA_FOLHA`]) ou largura fixa que não cabe; vão raso depois do trilho (menos de
//! [`PROFUNDIDADE_MINIMA_DEPOIS_DO_TRILHO`] de profundidade para o interior). O motor não
//! desvia de colisão o trilho (ver `ferragens`).
//!
//! # Montagem por fora (`MontagemCorrer::Externa`)
//!
//! Tudo aqui é **proposta do programador, a conferir com a marcenaria**.
//!
//! - **Condição.** O vão das portas precisa ir da base ao tampo da caixa (o vão inteiro do
//!   trecho, ou um vão de divisórias verticais: nenhum vão acima dele pode estar dividido
//!   horizontalmente). Senão: pendência [`FrenteInvalida`](CodigoPendencia) ("precisa ir da base
//!   ao tampo") e a frente não é gerada.
//! - **Interior.** Não recua: nada muda dentro da caixa. O que muda é o tampo (inteiro) e a
//!   base da caixa, que **avançam** para a frente (Y negativo) `recuo_frontal + largura` do
//!   trilho (o maior, se houver mais de uma frente por fora no trecho): a profundidade dessas
//!   duas chapas cresce e o fundo fica onde está (ver `caixa`). Tampo em travessas ou ausente:
//!   só a base avança, e a metade de cima do trilho não é colocada, com pendência.
//! - **Junções.** As junções das laterais e das divisórias com a base e o tampo não mudam de
//!   lugar: o contato (a interseção das caixas em Y) continua de 0 até a profundidade das
//!   laterais, e as ferragens são medidas dali. Só a borda de baixo (ou de cima) da peça
//!   ganha um pedaço sem furo na frente. O rasgo do fundo e a fita de frente seguem a chapa (a
//!   fita da borda da frente fica na nova borda da frente).
//! - **Folhas.** X: de `face de fora da lateral + folga_lateral` à `face de fora da outra
//!   lateral − folga_lateral`; onde o lado é uma divisória, a regra de bordas da sobreposição
//!   total das frentes (meio da divisória menos metade de `entre_portas`). Z: a altura livre
//!   entre a face de baixo do tampo e a de cima da base, menos `desconto_altura`, centrada,
//!   como na montagem por dentro. Y: os planos da regra do trilho **espelhados** para a faixa
//!   de `−(recuo_frontal + largura)` a `−recuo_frontal` (o plano 0, o de trás, é o mais perto da
//!   caixa).
//! - **Trilho.** Superior na face de baixo do tampo e inferior na de cima da base, dentro da
//!   parte avançada, com a mesma fixação (parafusos ou canal). Comprimento: a largura coberta
//!   (faces de fora das laterais, ou o meio da divisória) menos `comprimento_desconto`, **mas
//!   nunca além da peça que o recebe**: o tampo e a base ficam *entre* as laterais, então o
//!   trilho vai de uma face de dentro à outra (descontado), e não de uma face de fora à outra.
//! - **Colisão.** Com gaveteiro no vão, as frentes de gaveta continuam de −espessura a 0, e a
//!   folha do plano de trás pode bater nelas se `recuo_frontal` for menor que a espessura da
//!   frente: pendência de aviso (a verificação de colisão também acusa). O trilho, como na
//!   montagem por dentro, não desvia de colisão.

use std::collections::BTreeSet;

use modelo::{
    Chave, Conteudo, FOLHAS_MAXIMAS, FOLHAS_MINIMAS, Frente, Medida, MontagemCorrer, Papel,
    RegraFuracao, RegraTrilho, Sentido, Sobreposicao, Vao,
};

use crate::geometria::Eixo;
use crate::medidas::{arredondar, dividir, metade, mm};
use crate::motor::chaves::indice;
use crate::motor::construcao::{Construcao, Fita, coletar_gaveteiros};
use crate::motor::intencao::{AlvoPuxador, Intencao, LadoDobradica};
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

/// Largura mínima de uma folha de correr (proposta do programador: 100 mm).
pub const LARGURA_MINIMA_DA_FOLHA: Medida = mm(100);

/// Profundidade mínima que sobra para o interior depois do trilho (proposta: 100 mm).
pub const PROFUNDIDADE_MINIMA_DEPOIS_DO_TRILHO: Medida = mm(100);

/// O que a construção decidiu de uma frente de correr antes de gerar o interior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlanoDeCorrer {
    /// O vão das portas.
    pub vao: u32,
    /// Montagem por fora da caixa.
    pub externa: bool,
    /// A regra do trilho; `None` se não há trilho utilizável.
    pub regra: Option<RegraTrilho>,
}

/// O vão `no` na árvore.
fn achar(v: &Vao, no: u32) -> Option<&Vao> {
    if v.no == no {
        return Some(v);
    }
    match &v.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| achar(&p.vao, no)),
    }
}

/// Os vãos-folha (livres) do vão.
fn folhas_do_vao(v: &Vao, saida: &mut BTreeSet<u32>) {
    match &v.conteudo {
        Conteudo::Livre(_) => {
            saida.insert(v.no);
        }
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                folhas_do_vao(&p.vao, saida);
            }
        }
    }
}

fn folhas(v: &Vao) -> BTreeSet<u32> {
    let mut s = BTreeSet::new();
    folhas_do_vao(v, &mut s);
    s
}

/// Se o vão `no` vai da base ao tampo da caixa: nenhum vão acima dele (na árvore) está dividido
/// em horizontal (as divisórias deitadas o limitariam embaixo ou em cima). `None` se não existe.
fn vai_da_base_ao_tampo(v: &Vao, no: u32) -> Option<bool> {
    if v.no == no {
        return Some(true);
    }
    match &v.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { sentido, partes } => partes
            .iter()
            .find_map(|p| vai_da_base_ao_tampo(&p.vao, no))
            .map(|ok| ok && *sentido == Sentido::Vertical),
    }
}

/// O vão das portas da frente que cobre `cobre` (ver o [módulo](self)), ou o motivo de não
/// haver um.
pub(crate) fn vao_das_portas(raiz: &Vao, cobre: &[u32]) -> Result<u32, String> {
    let mut cobertos = BTreeSet::new();
    for n in cobre {
        let Some(v) = achar(raiz, *n) else {
            return Err(format!("a frente cobre o vão do nó {n}, que não existe"));
        };
        cobertos.extend(folhas(v));
    }
    if cobertos.is_empty() {
        return Err("a frente não cobre nenhum vão".to_string());
    }
    // Desce da raiz enquanto algum filho ainda contém tudo o que a frente cobre.
    let mut atual = raiz;
    while let Conteudo::Dividido { partes, .. } = &atual.conteudo {
        let Some(filho) = partes
            .iter()
            .map(|p| &p.vao)
            .find(|v| cobertos.is_subset(&folhas(v)))
        else {
            break;
        };
        atual = filho;
    }
    let todos = folhas(atual);
    if todos != cobertos {
        let faltam: Vec<String> = todos.difference(&cobertos).map(u32::to_string).collect();
        return Err(format!(
            "a frente de correr precisa cobrir todos os vãos do vão das portas (o do nó {}), e \
             não cobre o(s) vão(s) do(s) nó(s) {}; faça a frente cobrir o vão inteiro",
            atual.no,
            faltam.join(", ")
        ));
    }
    Ok(atual.no)
}

impl Construcao<'_> {
    fn chave_correr(&self, f: &Frente, i: usize) -> Chave {
        Chave::no_trecho(self.indice, f.no, Papel::PortaCorrer, indice(i))
    }

    /// Antes de gerar o interior: acha o vão das portas de cada frente de correr e o recuo que
    /// o trilho pede (ver o [módulo](self)).
    pub(crate) fn preparar_correr(&mut self) {
        for f in &self.trecho.frentes {
            if f.tipo != modelo::TipoFrente::Correr
                || self
                    .ignorados
                    .contains(&crate::motor::conflitos::Ignorado::Frente(f.no))
            {
                continue;
            }
            let chave = self.chave_correr(f, 0);
            let Some(cor) = f.correr.as_ref() else {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave),
                    "a frente de correr não tem as folhas definidas; não foi gerada".into(),
                );
                continue;
            };
            if !(FOLHAS_MINIMAS..=FOLHAS_MAXIMAS).contains(&cor.larguras.len()) {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave),
                    format!(
                        "a porta de correr tem {} folha(s); o motor aceita de {FOLHAS_MINIMAS} a \
                         {FOLHAS_MAXIMAS}; não foi gerada",
                        cor.larguras.len()
                    ),
                );
                continue;
            }
            let vao = match vao_das_portas(&self.trecho.interior, &f.cobre) {
                Ok(v) => v,
                Err(motivo) => {
                    self.pendencia(
                        CodigoPendencia::FrenteInvalida,
                        Some(chave),
                        format!("{motivo}; a porta de correr não foi gerada"),
                    );
                    continue;
                }
            };
            let externa = cor.montagem == MontagemCorrer::Externa;
            if externa && vai_da_base_ao_tampo(&self.trecho.interior, vao) != Some(true) {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave),
                    format!(
                        "a porta de correr por fora precisa ir da base ao tampo, e o vão das                          portas (o do nó {vao}) está dentro de uma divisão horizontal; faça a                          frente cobrir um vão que vá da base ao tampo, ou use a montagem por                          dentro; a porta de correr não foi gerada"
                    ),
                );
                continue;
            }
            let regra = self.regra_do_trilho(f, &chave);
            if let Some(r) = &regra {
                if externa {
                    // O interior não recua: o tampo e a base avançam para a frente.
                    let avanco = arredondar(r.recuo_frontal) + arredondar(r.largura);
                    self.avanco_frontal = self.avanco_frontal.max(avanco);
                    self.avisar_gaveteiro_atras_da_folha(vao, r, &chave);
                } else {
                    let espaco = arredondar(r.recuo_frontal)
                        + arredondar(r.largura)
                        + arredondar(self.receita.padrao.correr.folga_interior);
                    let atual = self.recuos.entry(vao).or_insert(espaco);
                    *atual = (*atual).max(espaco);
                }
            }
            self.correr.insert(
                f.no,
                PlanoDeCorrer {
                    vao,
                    externa,
                    regra,
                },
            );
        }
    }

    /// Montagem por fora: as frentes de gaveta do vão das portas ficam de −espessura a 0 (o
    /// interior não muda), e a folha do plano de trás começa em −`recuo_frontal`: se esse recuo
    /// é menor que a espessura da frente, a folha bate nelas. Só avisa (o trilho não desvia).
    fn avisar_gaveteiro_atras_da_folha(&mut self, vao: u32, r: &RegraTrilho, chave: &Chave) {
        let Some(v) = achar(&self.trecho.interior, vao) else {
            return;
        };
        let mut com_gaveteiro = BTreeSet::new();
        coletar_gaveteiros(v, &self.ignorados, &mut com_gaveteiro);
        if com_gaveteiro.is_empty() || arredondar(r.recuo_frontal) >= self.m.efr {
            return;
        }
        self.pendencia(
            CodigoPendencia::MedidaImpossivel,
            Some(chave.clone()),
            format!(
                "a porta de correr por fora fica a {} da frente da caixa, e as frentes de gaveta                  do vão têm {} de espessura: a folha de trás bate nelas; aumente o recuo frontal                  do trilho ou use a montagem por dentro",
                arredondar(r.recuo_frontal),
                self.m.efr
            ),
        );
    }

    /// A regra do trilho da frente; sem item, com item fora do catálogo ou de outra regra:
    /// pendência e `None`.
    fn regra_do_trilho(&mut self, f: &Frente, chave: &Chave) -> Option<RegraTrilho> {
        let Some(id) = f.correr.as_ref().and_then(|c| c.trilho) else {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                Some(chave.clone()),
                "porta de correr sem trilho: escolha um trilho do catálogo; as folhas foram \
                 geradas, mas o interior não recuou e não há trilho nem roldanas a fabricar"
                    .into(),
            );
            return None;
        };
        match self.catalogo.item(id).map(|i| (&i.regra, i.nome.clone())) {
            None => {
                self.pendencia(
                    CodigoPendencia::ItemAusente,
                    Some(chave.clone()),
                    format!("o trilho da porta de correr ({id}) não está no catálogo do projeto"),
                );
                None
            }
            Some((RegraFuracao::Trilho(r), _)) => Some(*r),
            Some((outra, nome)) => {
                let modelo = crate::regras::nome_do_modelo(outra);
                self.pendencia(
                    CodigoPendencia::RegraErrada,
                    Some(chave.clone()),
                    format!("o item \"{nome}\" usado como trilho tem regra de {modelo}"),
                );
                None
            }
        }
    }

    /// Gera as folhas, o trilho, as roldanas e os puxadores de uma frente de correr.
    pub(crate) fn correr(&mut self, f: &Frente) {
        let (Some(plano), Some(cor)) = (self.correr.get(&f.no).copied(), f.correr.as_ref()) else {
            return;
        };
        let Some(g) = self.vaos.get(&plano.vao).cloned() else {
            return;
        };
        let r = self.receita;
        let pc = r.padrao.correr;
        let regra = plano.regra.unwrap_or_default();
        let chave0 = self.chave_correr(f, 0);
        let n = cor.larguras.len();
        let n_i32 = i32::try_from(n).unwrap_or(i32::MAX);

        // X: larguras e começos.
        let folga = arredondar(pc.folga_lateral);
        let sobre = arredondar(pc.sobreposicao_folhas);
        let (x0, x1) = if plano.externa {
            // Por fora: de face de fora a face de fora (lateral) ou pela regra de bordas da
            // sobreposição total das frentes (divisória).
            (
                if g.esq.externo {
                    g.esq.referencia + folga
                } else {
                    self.borda_frente(g.x.0, &g.esq, -1, Sobreposicao::Total)
                },
                if g.dir.externo {
                    g.dir.referencia - folga
                } else {
                    self.borda_frente(g.x.1, &g.dir, 1, Sobreposicao::Total)
                },
            )
        } else {
            (g.x.0 + folga, g.x.1 - folga)
        };
        let total = (x1 - x0) + sobre * (n_i32 - 1);
        self.conferir_so_fixas(f.no, &cor.larguras, total, "as folhas da porta de correr");
        let larguras = dividir(total, &cor.larguras);
        if let Some((i, l)) = larguras
            .iter()
            .enumerate()
            .find(|(_, l)| **l < LARGURA_MINIMA_DA_FOLHA)
        {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave0),
                format!(
                    "a folha {} da porta de correr sairia com {l} de largura, menos que o mínimo \
                     de {LARGURA_MINIMA_DA_FOLHA} (vão de {} para {n} folhas com sobreposição de \
                     {sobre}); reduza a largura fixa, tire folhas ou aumente o vão; as folhas \
                     não foram geradas",
                    i + 1,
                    x1 - x0
                ),
            );
            return;
        }

        // Z: centrada na altura livre.
        let livre = g.z.1 - g.z.0;
        let altura = livre - arredondar(regra.desconto_altura);
        if altura <= mm(0) {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave0),
                format!(
                    "a altura livre do vão ({livre}) não cobre o desconto do trilho ({}); as \
                     folhas não foram geradas",
                    arredondar(regra.desconto_altura)
                ),
            );
            return;
        }
        let z0 = g.z.0 + arredondar(metade(livre - altura));
        let z = (z0, z0 + altura);

        // Y: o eixo do plano de cada folha. Por fora, os planos da regra são espelhados para a
        // faixa de −(recuo + largura) a −recuo (o plano 0 continua o de trás, o mais perto da
        // caixa): o eixo `e` (medido da frente da caixa para dentro) vira `e − 2·recuo − largura`.
        let espelho = if plano.externa {
            arredondar(regra.recuo_frontal) * 2 + arredondar(regra.largura)
        } else {
            mm(0)
        };
        let eixos = regra.eixos_dos_planos();
        let efr = self.m.efr;
        let fita = Fita::Regra(
            r.padrao.fita.frentes,
            self.trecho.caixa.material_fita_frente,
        );
        let mut inicio = x0;
        let mut primeira: Option<Chave> = None;
        for (i, w) in larguras.iter().enumerate() {
            let x = (inicio, inicio + *w);
            inicio = inicio + *w - sobre;
            let eixo = eixos
                .get(regra.plano_da_folha(i))
                .copied()
                .unwrap_or_default();
            let y0 = arredondar(eixo - espelho - metade(efr));
            let chave = self.chave_correr(f, i);
            let ok = self.nova_peca(
                chave.clone(),
                self.trecho.caixa.material_frente,
                (x, (y0, y0 + efr), z),
                ori::FRENTE,
                fita,
                Eixo::Z,
            );
            if !ok {
                continue;
            }
            if i == 0 {
                primeira = Some(chave.clone());
            }
            if let Some(item) = f.puxador {
                // O canto de fora: o puxador fica no canto oposto ao do "lado das dobradiças".
                let lado = if 2 * i < n - 1 {
                    LadoDobradica::Direita
                } else {
                    LadoDobradica::Esquerda
                };
                self.intencoes.push(Intencao::Puxador {
                    frente: chave.clone(),
                    item,
                    alvo: AlvoPuxador::Porta {
                        dobradica: lado,
                        em_baixo: matches!(self.trecho.caixa.base, modelo::Base::Suspenso),
                    },
                });
            }
            if let Some(item) = cor.roldanas {
                self.intencoes
                    .push(Intencao::Roldana { folha: chave, item });
            }
        }

        // Vão raso: o que sobra para o interior depois do trilho.
        if plano.regra.is_some()
            && !plano.externa
            && g.y.1 - g.y.0 < PROFUNDIDADE_MINIMA_DEPOIS_DO_TRILHO
        {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(self.chave_correr(f, 0)),
                format!(
                    "o vão é raso para a porta de correr: depois do trilho sobram {} de \
                     profundidade para o interior (o mínimo é {}); aumente a profundidade da \
                     caixa ou escolha um trilho mais estreito",
                    g.y.1 - g.y.0,
                    PROFUNDIDADE_MINIMA_DEPOIS_DO_TRILHO
                ),
            );
        }

        // Trilho: superior e inferior.
        let (Some(item), Some(folha0)) = (cor.trilho, primeira) else {
            return;
        };
        if plano.regra.is_none() {
            return;
        }
        let desconto = arredondar(metade(regra.comprimento_desconto));
        // Por dentro, a largura livre do vão; por fora, a largura coberta (faces de fora das
        // laterais, ou o meio da divisória), sem passar da peça que recebe o trilho (o tampo e a
        // base ficam entre as laterais).
        let (de, ate) = if plano.externa {
            (
                g.esq.referencia.max(self.m.e),
                g.dir.referencia.min(self.m.l - self.m.e),
            )
        } else {
            g.x
        };
        let faixa = (
            de + self.deslocamento_x + desconto,
            ate + self.deslocamento_x - desconto,
        );
        for (idx, (lado, nome)) in [(&g.cima, "de cima"), (&g.baixo, "de baixo")]
            .into_iter()
            .enumerate()
        {
            match lado.chapas.as_slice() {
                [peca] => self.intencoes.push(Intencao::Trilho {
                    peca: peca.clone(),
                    folha: folha0.clone(),
                    item,
                    x: faixa,
                    indice: indice(idx),
                }),
                outras => {
                    let porque = if outras.is_empty() {
                        "não há"
                    } else {
                        "só há travessas, e não"
                    };
                    self.pendencia(
                        CodigoPendencia::FrenteInvalida,
                        Some(folha0.clone()),
                        format!(
                            "{porque} peça inteira {nome} do vão para receber o trilho da porta \
                             de correr (a falta de tampo ou de base impede o trilho); essa metade \
                             do trilho não foi colocada"
                        ),
                    );
                }
            }
        }
    }
}
