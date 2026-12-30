//! Eletrodutos pela sessão (E4, partes 2 e 3). Sugerir e esquecer valem para um nível e uma família;
//! ligar, mudar a flecha ou o percurso e apagar agem em eletrodutos escolhidos. Cada comando é um
//! passo só de desfazer, e um comando sem mudança não cria passo. Os avisos da elétrica são uma
//! lista própria: não entram em "A definir" (plano, seção 7).

use std::collections::BTreeSet;

use modelo::{
    Eletroduto, Erro, EstadoDoEletroduto, FamiliaDoPonto, Fase, Id, Nivel, PercursoDoEletroduto,
    Ponto, PontoPlanta, Projeto, TipoDePonto, Tx, flecha_padrao, nivel_do_ponto, podem_ser_ligados,
    posicao_do_ponto_em_planta, sugerir_eletrodutos,
};

use super::Sessao;
use crate::selecao::Item;

/// Grava a flecha nova de um eletroduto dentro de uma transação: ele vira `Manual`. Quem chama
/// decide o nome do passo de desfazer (E6a: a planta grava pelo mesmo caminho).
pub(crate) fn gravar_flecha(tx: &mut Tx<'_>, id: Id<Eletroduto>, flecha: f64) -> Result<(), Erro> {
    tx.alterar(id, |e| {
        e.flecha = flecha;
        e.estado = EstadoDoEletroduto::Manual;
    })
}

const SOMENTE_LEITURA: &str = "O projeto está aberto somente para leitura.";
const NAO_EXISTE: &str = "Esse eletroduto não existe mais.";
const PONTO_NAO_EXISTE: &str = "Esse ponto não existe mais.";

/// O que a sugestão fez no nível e na família: quantos sugeridos valem agora, quantos manuais
/// ficaram e quantos apagados continuam respeitados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumoDaSugestao {
    pub sugeridos: usize,
    pub mantidos: usize,
    pub apagados_respeitados: usize,
}

impl ResumoDaSugestao {
    /// A frase da barra, por exemplo "12 sugeridos, 3 seus mantidos, 1 apagado respeitado.".
    pub fn mensagem(&self) -> String {
        format!(
            "{}, {}, {}.",
            contagem(self.sugeridos, "sugerido", "sugeridos"),
            contagem(self.mantidos, "seu mantido", "seus mantidos"),
            contagem(
                self.apagados_respeitados,
                "apagado respeitado",
                "apagados respeitados"
            ),
        )
    }
}

/// Um aviso da elétrica: o texto, e o ponto ou o eletroduto a que ele se refere, se houver.
#[derive(Clone, Debug, PartialEq)]
pub struct AvisoDaEletrica {
    pub texto: String,
    pub ponto: Option<Id<Ponto>>,
    pub eletroduto: Option<Id<Eletroduto>>,
}

fn contagem(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
}

fn distancia(p: PontoPlanta, q: PontoPlanta) -> f64 {
    (p.x - q.x).hypot(p.y - q.y)
}

fn mesmo_par(e: &Eletroduto, a: Id<Ponto>, b: Id<Ponto>) -> bool {
    (e.a == a && e.b == b) || (e.a == b && e.b == a)
}

/// A conta de `ligar_pontos`, sem gravar e sem tela (E6b: a planta usa a mesma). Devolve o id do
/// eletroduto recusado a reaproveitar, se houver, e o eletroduto novo: `Teto`, `Manual` e a flecha
/// padrão do comprimento. Erro: a mensagem para quem chamou; nada muda.
pub(crate) fn preparar_ligacao(
    projeto: &Projeto,
    a: Id<Ponto>,
    b: Id<Ponto>,
) -> Result<(Option<Id<Eletroduto>>, Eletroduto), String> {
    if a == b {
        return Err("Escolha dois pontos diferentes.".into());
    }
    let (Some(pa), Some(pb)) = (projeto.pontos().obter(a), projeto.pontos().obter(b)) else {
        return Err(PONTO_NAO_EXISTE.into());
    };
    if !podem_ser_ligados(pa.tipo, pb.tipo) {
        return Err(format!(
            "{} e {} não se ligam por eletroduto.",
            pa.tipo.nome(),
            pb.tipo.nome()
        ));
    }
    if nivel_do_ponto(projeto, pa) != nivel_do_ponto(projeto, pb) {
        return Err("Os dois pontos precisam estar no mesmo nível.".into());
    }
    let existente = projeto
        .eletrodutos()
        .iter()
        .find(|(_, e)| mesmo_par(e, a, b))
        .map(|(id, e)| (id, e.estado));
    let recusado = match existente {
        Some((_, EstadoDoEletroduto::Sugerido | EstadoDoEletroduto::Manual)) => {
            return Err("Esses pontos já estão ligados.".into());
        }
        Some((id, _)) => Some(id),
        None => None,
    };
    let (Some(qa), Some(qb)) = (
        posicao_do_ponto_em_planta(projeto, pa),
        posicao_do_ponto_em_planta(projeto, pb),
    ) else {
        return Err("Esse ponto não tem posição na planta.".into());
    };
    let d = distancia(qa, qb);
    if d < 1.0 {
        return Err("Os dois pontos estão no mesmo lugar.".into());
    }
    let novo = Eletroduto {
        a,
        b,
        percurso: PercursoDoEletroduto::Teto,
        flecha: flecha_padrao(d),
        estado: EstadoDoEletroduto::Manual,
    };
    Ok((recusado, novo))
}

/// O eletroduto é do nível e da família: uma ponta, pelo menos, está no nível; e cada ponta que não
/// é quadro é da família (quadro com quadro é de todas as famílias).
fn do_nivel_e_familia(
    projeto: &Projeto,
    e: &Eletroduto,
    nivel: Option<Id<Nivel>>,
    familia: FamiliaDoPonto,
) -> bool {
    let pontas: Vec<&Ponto> = [e.a, e.b]
        .iter()
        .filter_map(|id| projeto.pontos().obter(*id))
        .collect();
    if pontas.len() != 2 {
        return false;
    }
    let no_nivel = pontas.iter().any(|p| nivel_do_ponto(projeto, p) == nivel);
    let da_familia = pontas
        .iter()
        .filter(|p| p.tipo.familia() != FamiliaDoPonto::Quadro)
        .all(|p| p.tipo.familia() == familia);
    no_nivel && da_familia
}

fn eh_interruptor(p: &Ponto) -> bool {
    matches!(
        p.tipo,
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
    )
}

/// Um ponto do nível que conta para os avisos: com posição em planta e que não é a demolir.
struct PontoDoNivel<'a> {
    id: Id<Ponto>,
    ponto: &'a Ponto,
    local: PontoPlanta,
}

fn aviso(
    texto: impl Into<String>,
    ponto: Option<Id<Ponto>>,
    eletroduto: Option<Id<Eletroduto>>,
) -> AvisoDaEletrica {
    AvisoDaEletrica {
        texto: texto.into(),
        ponto,
        eletroduto,
    }
}

/// O eletroduto é do nível e tem ao menos uma ponta que não é quadro, que é da família, no nível.
/// Vale também para o recusado: ele diz que a família tem eletroduto. Quadro com quadro não conta.
fn tem_ponta_da_familia(
    projeto: &Projeto,
    e: &Eletroduto,
    nivel: Option<Id<Nivel>>,
    familia: FamiliaDoPonto,
) -> bool {
    [e.a, e.b].iter().any(|id| {
        projeto.pontos().obter(*id).is_some_and(|p| {
            p.tipo.familia() == familia
                && p.tipo.familia() != FamiliaDoPonto::Quadro
                && nivel_do_ponto(projeto, p) == nivel
        })
    })
}

/// O ponto `x` está ligado: um eletroduto não recusado com uma ponta em `x` ou em outro ponto da
/// mesma família na mesma posição, e que conta para essa ponta (ver `conta_para_a_ponta`).
fn ligado(projeto: &Projeto, pontos: &[PontoDoNivel], x: &PontoDoNivel, tem_quadro: bool) -> bool {
    let familia = x.ponto.tipo.familia();
    let mesmo_lugar: Vec<Id<Ponto>> = pontos
        .iter()
        .filter(|o| o.ponto.tipo.familia() == familia && distancia(o.local, x.local) < 1.0)
        .map(|o| o.id)
        .collect();
    projeto.eletrodutos().iter().any(|(id, e)| {
        e.estado != EstadoDoEletroduto::Recusado
            && [e.a, e.b].iter().any(|ponta| {
                mesmo_lugar.contains(ponta)
                    && conta_para_a_ponta(projeto, id, e, *ponta, tem_quadro)
            })
    })
}

/// Um eletroduto conta para a ponta `ponta`. Para o interruptor, sempre. Para a luz ligada a um
/// interruptor, só se esse interruptor tem outro eletroduto não recusado: quadro–S–luz é ligação
/// real; S–luz sozinho, com o quadro apagado, deixa a luz solta.
fn conta_para_a_ponta(
    projeto: &Projeto,
    id: Id<Eletroduto>,
    e: &Eletroduto,
    ponta: Id<Ponto>,
    tem_quadro: bool,
) -> bool {
    let outra = if e.a == ponta { e.b } else { e.a };
    let (Some(p), Some(o)) = (projeto.pontos().obter(ponta), projeto.pontos().obter(outra)) else {
        return false;
    };
    if !eh_interruptor(o) || eh_interruptor(p) {
        return true;
    }
    // Sem quadro no nível, S–luz é a única ligação que o interruptor tem: a luz conta.
    if !tem_quadro {
        return true;
    }
    projeto.eletrodutos().iter().any(|(outro_id, f)| {
        outro_id != id && f.estado != EstadoDoEletroduto::Recusado && (f.a == outra || f.b == outra)
    })
}

/// Os avisos da elétrica do nível, na ordem de cada item e por `Id`. Função pura: não grava nada e
/// não entra em "A definir". Ponto a demolir não conta.
pub fn avisos_da_eletrica(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> Vec<AvisoDaEletrica> {
    let pontos: Vec<PontoDoNivel> = projeto
        .pontos()
        .iter()
        .filter(|(_, p)| p.fase != Fase::Demolir && nivel_do_ponto(projeto, p) == nivel)
        .filter_map(|(id, p)| {
            posicao_do_ponto_em_planta(projeto, p).map(|local| PontoDoNivel {
                id,
                ponto: p,
                local,
            })
        })
        .collect();
    let mut avisos = Vec::new();

    // 1. Nível sem quadro: há ponto de Luz, Força ou Dados e nenhum quadro.
    let eletricos = pontos.iter().any(|x| {
        matches!(
            x.ponto.tipo.familia(),
            FamiliaDoPonto::Luz | FamiliaDoPonto::Forca | FamiliaDoPonto::Dados
        )
    });
    let tem_quadro = pontos
        .iter()
        .any(|x| x.ponto.tipo.familia() == FamiliaDoPonto::Quadro);
    if eletricos && !tem_quadro {
        avisos.push(aviso("Nível sem quadro", None, None));
    }

    // Cada luz tem uma letra só, a primeira (D13): é a que o desenho mostra.
    let letras_das_luzes: BTreeSet<&str> = pontos
        .iter()
        .filter(|x| x.ponto.tipo.familia() == FamiliaDoPonto::Luz && !eh_interruptor(x.ponto))
        .filter_map(|x| x.ponto.comandos.first().map(String::as_str))
        .collect();
    let letras_dos_interruptores: BTreeSet<&str> = pontos
        .iter()
        .filter(|x| eh_interruptor(x.ponto))
        .flat_map(|x| x.ponto.comandos.iter().map(String::as_str))
        .collect();

    // 2. Interruptor sem luz ligada: sem letra, ou com uma letra que nenhuma luz do nível tem.
    for x in pontos.iter().filter(|x| eh_interruptor(x.ponto)) {
        if x.ponto.comandos.is_empty() {
            avisos.push(aviso("Interruptor sem luz ligada", Some(x.id), None));
        }
        for letra in &x.ponto.comandos {
            if !letras_das_luzes.contains(letra.as_str()) {
                avisos.push(aviso(
                    format!("Interruptor sem luz ligada (tecla {letra})"),
                    Some(x.id),
                    None,
                ));
            }
        }
    }

    // 3. Luz sem interruptor: sem letra, ou com uma letra que nenhum interruptor do nível tem.
    for x in pontos
        .iter()
        .filter(|x| x.ponto.tipo.familia() == FamiliaDoPonto::Luz && !eh_interruptor(x.ponto))
    {
        let sem_letra = x.ponto.comandos.is_empty();
        let letra_sem_interruptor = x
            .ponto
            .comandos
            .first()
            .is_some_and(|l| !letras_dos_interruptores.contains(l.as_str()));
        if sem_letra || letra_sem_interruptor {
            avisos.push(aviso("Luz sem interruptor", Some(x.id), None));
        }
    }

    // 4. Ponto sem eletroduto: a família do ponto tem eletroduto no nível (recusado conta, quadro
    // com quadro não), e o ponto não está ligado. Quadro não entra; interruptor sem letra não
    // recebe este aviso, porque já recebe o dele.
    for x in &pontos {
        let familia = x.ponto.tipo.familia();
        if familia == FamiliaDoPonto::Quadro
            || (eh_interruptor(x.ponto) && x.ponto.comandos.is_empty())
        {
            continue;
        }
        let familia_tem = projeto
            .eletrodutos()
            .iter()
            .any(|(_, e)| tem_ponta_da_familia(projeto, e, nivel, familia));
        if !familia_tem {
            continue;
        }
        // Ponto na posição de um quadro está ligado.
        let no_quadro = pontos.iter().any(|o| {
            o.ponto.tipo.familia() == FamiliaDoPonto::Quadro && distancia(o.local, x.local) < 1.0
        });
        if no_quadro || ligado(projeto, &pontos, x, tem_quadro) {
            continue;
        }
        avisos.push(aviso("Ponto sem eletroduto", Some(x.id), None));
    }

    // 5. Eletroduto que não aparece: não recusado, com uma ponta no nível, e que não é um par que
    // o `podem_ser_ligados` aceita, ou com uma ponta sem posição em planta, ou com níveis diferentes,
    // ou com as duas pontas a menos de 1 mm.
    for (id, e) in projeto.eletrodutos().iter() {
        if e.estado == EstadoDoEletroduto::Recusado {
            continue;
        }
        let (Some(pa), Some(pb)) = (projeto.pontos().obter(e.a), projeto.pontos().obter(e.b))
        else {
            continue;
        };
        if pa.fase == Fase::Demolir || pb.fase == Fase::Demolir {
            continue;
        }
        let (na, nb) = (nivel_do_ponto(projeto, pa), nivel_do_ponto(projeto, pb));
        if na != nivel && nb != nivel {
            continue;
        }
        let nao_pode = !podem_ser_ligados(pa.tipo, pb.tipo);
        let (posa, posb) = (
            posicao_do_ponto_em_planta(projeto, pa),
            posicao_do_ponto_em_planta(projeto, pb),
        );
        let sem_lugar = posa.is_none() || posb.is_none();
        let mesmo_lugar = matches!((posa, posb), (Some(p), Some(q)) if distancia(p, q) < 1.0);
        if na != nb || nao_pode || sem_lugar || mesmo_lugar {
            avisos.push(aviso("Eletroduto que não aparece", None, Some(id)));
        }
    }
    avisos
}

impl Sessao {
    fn recusa_se_somente_leitura(&self) -> Result<(), String> {
        if self.somente_leitura() {
            Err(SOMENTE_LEITURA.into())
        } else {
            Ok(())
        }
    }

    /// Os eletrodutos dados que mudam com `mudou`. Um recusado, ou um id que não existe, recusa.
    fn mudancas_em(
        &self,
        ids: &[Id<Eletroduto>],
        mudou: impl Fn(&Eletroduto) -> bool,
    ) -> Result<Vec<Id<Eletroduto>>, String> {
        let projeto = self.projeto();
        let mut mudar = Vec::new();
        for id in ids {
            let e = projeto
                .eletrodutos()
                .obter(*id)
                .ok_or_else(|| NAO_EXISTE.to_string())?;
            if e.estado == EstadoDoEletroduto::Recusado {
                return Err(NAO_EXISTE.into());
            }
            if mudou(e) {
                mudar.push(*id);
            }
        }
        Ok(mudar)
    }

    /// Sugere os eletrodutos do nível e da família. Os sugeridos atuais que são iguais aos novos
    /// (mesmo par, sentido, flecha e percurso) ficam com o mesmo Id; os outros saem; os que faltam
    /// entram. Sem mudança, não há passo de desfazer.
    pub fn sugerir_eletrodutos(
        &mut self,
        nivel: Option<Id<Nivel>>,
        familia: FamiliaDoPonto,
    ) -> Result<ResumoDaSugestao, String> {
        self.recusa_se_somente_leitura()?;
        if familia == FamiliaDoPonto::Hidraulica {
            return Err("Hidráulica não tem eletroduto.".into());
        }
        if familia == FamiliaDoPonto::Dados {
            return Err("Dados e TV não têm sugestão: ligue os pontos à mão.".into());
        }
        let novos = sugerir_eletrodutos(self.projeto(), nivel, familia);
        let (atuais, mantidos, apagados) = {
            let projeto = self.projeto();
            let mut atuais: Vec<(Id<Eletroduto>, Eletroduto)> = Vec::new();
            let (mut mantidos, mut apagados) = (0, 0);
            for (id, e) in projeto.eletrodutos().iter() {
                let da_familia = do_nivel_e_familia(projeto, e, nivel, familia);
                // Força também retira o sugerido que virou dados (tomada trocada para dados): ele não
                // é mais de Força e, sem isto, o quadro-dados nunca sairia.
                let dados_sugerido = familia == FamiliaDoPonto::Forca
                    && e.estado == EstadoDoEletroduto::Sugerido
                    && do_nivel_e_familia(projeto, e, nivel, FamiliaDoPonto::Dados);
                if !da_familia && !dados_sugerido {
                    continue;
                }
                match e.estado {
                    EstadoDoEletroduto::Sugerido => atuais.push((id, e.clone())),
                    EstadoDoEletroduto::Manual => mantidos += 1,
                    EstadoDoEletroduto::Recusado => apagados += 1,
                }
            }
            (atuais, mantidos, apagados)
        };
        let mut usados = vec![false; novos.len()];
        let mut sair = Vec::new();
        for (id, atual) in &atuais {
            let igual = novos.iter().enumerate().position(|(j, n)| {
                !usados[j]
                    && n.a == atual.a
                    && n.b == atual.b
                    && n.flecha == atual.flecha
                    && n.percurso == atual.percurso
            });
            match igual {
                Some(j) => usados[j] = true,
                None => sair.push(*id),
            }
        }
        let entrar: Vec<Eletroduto> = novos
            .iter()
            .enumerate()
            .filter(|(j, _)| !usados[*j])
            .map(|(_, n)| n.clone())
            .collect();
        let resumo = ResumoDaSugestao {
            sugeridos: novos.len(),
            mantidos,
            apagados_respeitados: apagados,
        };
        if !sair.is_empty() || !entrar.is_empty() {
            self.aplicar_no_projeto(|projeto| {
                projeto.transacao("Sugerir eletrodutos", |tx| {
                    for id in sair {
                        tx.remover(id)?;
                    }
                    for e in entrar {
                        tx.inserir(e);
                    }
                    Ok::<_, Erro>(())
                })
            })?;
        }
        self.limpar_eletrodutos_da_selecao();
        self.mensagem = resumo.mensagem();
        Ok(resumo)
    }

    /// Há eletroduto apagado (`Recusado`) no nível e na família? A tela usa para habilitar "Esquecer apagados".
    pub fn ha_eletrodutos_apagados(
        &self,
        nivel: Option<Id<Nivel>>,
        familia: FamiliaDoPonto,
    ) -> bool {
        let projeto = self.projeto();
        projeto.eletrodutos().iter().any(|(_, e)| {
            e.estado == EstadoDoEletroduto::Recusado
                && do_nivel_e_familia(projeto, e, nivel, familia)
        })
    }

    /// Tira de vez os eletrodutos apagados (`Recusado`) do nível e da família. Devolve quantos saíram.
    pub fn esquecer_eletrodutos_apagados(
        &mut self,
        nivel: Option<Id<Nivel>>,
        familia: FamiliaDoPonto,
    ) -> Result<usize, String> {
        self.recusa_se_somente_leitura()?;
        let ids: Vec<Id<Eletroduto>> = {
            let projeto = self.projeto();
            projeto
                .eletrodutos()
                .iter()
                .filter(|(_, e)| {
                    e.estado == EstadoDoEletroduto::Recusado
                        && do_nivel_e_familia(projeto, e, nivel, familia)
                })
                .map(|(id, _)| id)
                .collect()
        };
        if ids.is_empty() {
            self.mensagem = "Nada a esquecer.".into();
            return Ok(0);
        }
        let quantos = ids.len();
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Esquecer eletrodutos apagados", |tx| {
                for id in ids {
                    tx.remover(id)?;
                }
                Ok::<_, Erro>(())
            })
        })?;
        self.mensagem = format!(
            "{}.",
            contagem(quantos, "apagado esquecido", "apagados esquecidos")
        );
        Ok(quantos)
    }

    /// Liga dois pontos com um eletroduto `Manual`, `Teto` e a flecha padrão. Um par apagado
    /// (`Recusado`) vira `Manual` no mesmo registro, com o sentido, a flecha e o percurso novos.
    pub fn ligar_pontos(&mut self, a: Id<Ponto>, b: Id<Ponto>) -> Result<Id<Eletroduto>, String> {
        self.recusa_se_somente_leitura()?;
        let (recusado, novo) = preparar_ligacao(self.projeto(), a, b)?;
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Ligar pontos", |tx| match recusado {
                Some(id) => {
                    tx.alterar(id, |e| *e = novo)?;
                    Ok::<_, Erro>(id)
                }
                None => Ok::<_, Erro>(tx.inserir(novo)),
            })
        })?;
        self.mensagem = "Eletroduto criado.".into();
        Ok(id)
    }

    /// Muda a flecha de um eletroduto: ele vira `Manual`. Valor igual não cria passo nem muda o estado.
    pub fn mudar_flecha_do_eletroduto(
        &mut self,
        id: Id<Eletroduto>,
        flecha: f64,
    ) -> Result<(), String> {
        self.recusa_se_somente_leitura()?;
        let mudar = self.mudancas_em(&[id], |e| e.flecha != flecha)?;
        if mudar.is_empty() {
            return Ok(());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Mudar flecha do eletroduto", |tx| {
                gravar_flecha(tx, id, flecha)
            })
        })?;
        self.mensagem = "Curva mudada.".into();
        Ok(())
    }

    /// Troca o percurso de vários eletrodutos de uma vez; os que já têm o percurso ficam como estão.
    pub fn mudar_percurso_dos_eletrodutos(
        &mut self,
        ids: &[Id<Eletroduto>],
        percurso: PercursoDoEletroduto,
    ) -> Result<(), String> {
        self.recusa_se_somente_leitura()?;
        let mudar = self.mudancas_em(ids, |e| e.percurso != percurso)?;
        if mudar.is_empty() {
            return Ok(());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Mudar percurso dos eletrodutos", |tx| {
                for id in mudar {
                    tx.alterar(id, |e| {
                        e.percurso = percurso;
                        e.estado = EstadoDoEletroduto::Manual;
                    })?;
                }
                Ok::<_, Erro>(())
            })
        })?;
        self.mensagem = "Percurso mudado.".into();
        Ok(())
    }

    /// Tira da seleção do modelo os eletrodutos que não existem mais ou estão recusados (depois de
    /// sugerir ou apagar, o eletroduto pode ter saído do projeto).
    fn limpar_eletrodutos_da_selecao(&mut self) {
        let projeto = &self.projeto;
        self.selecao.manter_so(|item| match item {
            Item::Eletroduto(id) => projeto
                .eletrodutos()
                .obter(id)
                .is_some_and(|e| e.estado != EstadoDoEletroduto::Recusado),
            _ => true,
        });
    }

    /// Apaga eletrodutos: eles viram `Recusado`, e a sugestão não os propõe de novo.
    pub fn apagar_eletrodutos(&mut self, ids: &[Id<Eletroduto>]) -> Result<(), String> {
        self.recusa_se_somente_leitura()?;
        let apagar = self.mudancas_em(ids, |_| true)?;
        if apagar.is_empty() {
            return Ok(());
        }
        let quantos = apagar.len();
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Apagar eletrodutos", |tx| {
                for id in apagar {
                    tx.alterar(id, |e| e.estado = EstadoDoEletroduto::Recusado)?;
                }
                Ok::<_, Erro>(())
            })
        })?;
        self.limpar_eletrodutos_da_selecao();
        self.mensagem = format!(
            "{}.",
            contagem(quantos, "eletroduto apagado", "eletrodutos apagados")
        );
        Ok(())
    }
}
