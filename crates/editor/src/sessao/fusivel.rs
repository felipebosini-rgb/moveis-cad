//! Fusível do render (Q7): identifica qual bloco decorativo causou amostras inválidas
//! (NaN/infinito) ou brilho anômalo na luz indireta, deixa-o de fora da sessão de render
//! atual sem alterar o projeto e oferece isolá-lo (`B19`) ou ignorar.

use std::collections::{BTreeMap, BTreeSet};

use inspecao::Codigo;
use modelo::{Id, ObjetoMalha};
use vista3d::realista::indireta::ContadoresObjetoGpu;
use vista3d::{CenaVista, ReferenciaObjeto};

use super::{ErroQuarentena, Sessao};

/// Mínimo absoluto de amostras inválidas/brilho anômalo em uma leitura para disparar o fusível.
pub const LIMIAR_AMOSTRAS_FUSIVEL: u32 = 64;

/// Percentual mínimo das amostras que tocaram um objeto para disparar o fusível pela razão.
///
/// **Desligado por padrão (`None`).** Só o limite absoluto (`LIMIAR_AMOSTRAS_FUSIVEL`) vale até a
/// calibração. Motivo (S2 da revisão do PR 136): "tocadas" passou a contar o primeiro contato do
/// caminho, que costuma ser o objeto visto no pixel, e as anomalias continuam atribuídas ao objeto
/// do último rebatimento. Um objeto pequeno na tela e muito atingido por rebatimentos fica com a
/// razão inflada e vira suspeito com poucas anomalias. Ligar (`Some(percentual)`) somente depois de
/// calibrar na bancada b3-desempenho2.
pub const LIMIAR_PERCENTUAL_FUSIVEL: Option<u64> = None;

/// Número de leituras seguidas acima do limiar necessárias para promover um bloco a suspeito.
pub const LEITURAS_SEGUIDAS_FUSIVEL: u32 = 2;

/// Um bloco decorativo sinalizado pelo fusível do render nesta sessão.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuspeitoDoRender {
    pub objeto: Id<ObjetoMalha>,
    pub nome: String,
    /// `true` quando o bloco já havia sido liberado manualmente pela pessoa (`liberado_pela_pessoa`).
    pub ja_tinha_sido_liberado: bool,
    pub invalidas: u32,
    pub brilho_anomalo: u32,
    pub tocadas: u32,
}

impl SuspeitoDoRender {
    /// Mensagem exibida na barra de status da janela principal (enquanto a vista é a aba ativa).
    /// Diz o que de fato acontece: na vista o bloco sai só da luz indireta (a rasterização e o
    /// G-buffer ainda o desenham); a imagem exportada o deixa de fora por completo.
    pub fn mensagem_barra_status(&self) -> String {
        if self.ja_tinha_sido_liberado {
            format!(
                "O bloco {} (que já tinha sido liberado) causou erro de luz: saiu da luz indireta da vista e fica de fora da imagem exportada.",
                self.nome
            )
        } else {
            format!(
                "O bloco {} causou erro de luz: saiu da luz indireta da vista e fica de fora da imagem exportada.",
                self.nome
            )
        }
    }
}

/// Estado transitório do fusível do render na sessão (não altera o `.axarq` nem o histórico).
#[derive(Clone, Debug, Default)]
pub(super) struct EstadoFusivelRender {
    /// Quantas leituras seguidas cada decoração ultrapassou o limiar.
    leituras_seguidas: BTreeMap<Id<ObjetoMalha>, u32>,
    /// Suspeitos ativos nesta sessão (deixados de fora da BVH e da exportação até a pessoa agir).
    suspeitos: Vec<SuspeitoDoRender>,
    /// Blocos em que a pessoa escolheu "Ignorar" nesta sessão (voltam a renderizar e não são
    /// sugeridos de novo enquanto a sessão estiver aberta).
    ignorados: BTreeSet<Id<ObjetoMalha>>,
    /// Registros de diagnóstico quando uma chapa, ferragem ou ponto primário ultrapassou o limiar
    /// (chapas e ferragens nunca viram suspeitos).
    diagnostico_nao_decoracao: Vec<String>,
    /// Última leitura acumulada recebida (por `ObjetoVista::id`). A GPU acumula desde o começo da
    /// conta; a regra do limiar vale para a diferença entre leituras. `None` depois de a cena
    /// mudar (os ids mudam e a conta recomeça).
    pub(super) ultima_leitura: Option<Vec<ContadoresObjetoGpu>>,
}

/// `tocadas` é um `u32` que só cresce na GPU e, ao passar de `u32::MAX`, volta ao começo. Só conta
/// como volta quando o anterior está na metade alta da faixa: contagens desse tamanho não recomeçam
/// sozinhas, e uma conta zerada pela GPU parte de um valor pequeno. Sem isso, a volta parecia um
/// recomeço e a leitura inteira (já acumulada) entrava como se fosse a janela.
fn tocadas_deu_a_volta(anterior: u32, atual: u32) -> bool {
    atual < anterior && anterior > u32::MAX / 2
}

/// O que aconteceu entre duas leituras acumuladas: a diferença por objeto. Se `invalidas` ou
/// `brilho_anomalo` diminuíram, ou `tocadas` diminuiu sem dar a volta, a conta recomeçou (a GPU
/// zerou), e a leitura atual vale por inteiro. Uma volta de `tocadas` entra pela diferença com
/// `wrapping_sub`.
fn janela_entre_leituras(
    anterior: Option<&[ContadoresObjetoGpu]>,
    atual: &[ContadoresObjetoGpu],
) -> Vec<ContadoresObjetoGpu> {
    let Some(anterior) = anterior else {
        return atual.to_vec();
    };
    let par =
        |i: usize, c: &ContadoresObjetoGpu| (anterior.get(i).copied().unwrap_or_default(), *c);
    let recomecou = atual.iter().enumerate().any(|(i, c)| {
        let (a, c) = par(i, c);
        c.invalidas < a.invalidas
            || c.brilho_anomalo < a.brilho_anomalo
            || (c.tocadas < a.tocadas && !tocadas_deu_a_volta(a.tocadas, c.tocadas))
    });
    if recomecou {
        return atual.to_vec();
    }
    atual
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (a, c) = par(i, c);
            ContadoresObjetoGpu {
                invalidas: c.invalidas - a.invalidas,
                brilho_anomalo: c.brilho_anomalo - a.brilho_anomalo,
                tocadas: c.tocadas.wrapping_sub(a.tocadas),
            }
        })
        .collect()
}

/// Regra do limiar por leitura: `>= 64` ocorrências (inválidas + brilho anômalo). A razão sobre as
/// amostras tocadas só entra se `LIMIAR_PERCENTUAL_FUSIVEL` estiver ligada (hoje desligada).
pub fn estourou_limiar_fusivel(c: ContadoresObjetoGpu) -> bool {
    let anomalias = c.anomalias();
    if anomalias == 0 {
        return false;
    }
    if anomalias >= LIMIAR_AMOSTRAS_FUSIVEL {
        return true;
    }
    match LIMIAR_PERCENTUAL_FUSIVEL {
        Some(percentual) => {
            c.tocadas > 0 && u64::from(anomalias) * 100 >= u64::from(c.tocadas) * percentual
        }
        None => false,
    }
}

impl Sessao {
    /// Blocos decorativos atualmente marcados como suspeitos pelo fusível do render nesta sessão.
    pub fn suspeitos_do_render(&self) -> &[SuspeitoDoRender] {
        &self.fusivel_render.suspeitos
    }

    /// O primeiro suspeito não resolvido para exibição na barra de status.
    pub fn suspeito_do_render_ativo(&self) -> Option<&SuspeitoDoRender> {
        self.fusivel_render.suspeitos.first()
    }

    /// Conjunto de `Id<ObjetoMalha>` que devem ficar fora do render/exportação nesta sessão.
    pub fn objetos_excluidos_pelo_fusivel(&self) -> BTreeSet<Id<ObjetoMalha>> {
        self.fusivel_render
            .suspeitos
            .iter()
            .map(|s| s.objeto)
            .collect()
    }

    /// Conjunto de `ObjetoVista::id` correspondentes aos suspeitos ativos para exclusão na BVH.
    pub fn ids_vista_excluidos_pelo_fusivel(&self, cena: &CenaVista) -> BTreeSet<u32> {
        let excluidos = self.objetos_excluidos_pelo_fusivel();
        if excluidos.is_empty() {
            return BTreeSet::new();
        }
        cena.objetos
            .iter()
            .filter_map(|o| match o.referencia {
                ReferenciaObjeto::Decoracao { malha } if excluidos.contains(&malha) => Some(o.id),
                _ => None,
            })
            .collect()
    }

    /// Mensagens de diagnóstico geradas quando chapas, ferragens ou raios primários passaram do
    /// limiar (eles nunca viram suspeitos).
    pub fn diagnostico_fusivel_render(&self) -> &[String] {
        &self.fusivel_render.diagnostico_nao_decoracao
    }

    /// Processa uma leitura de contadores por objeto vinda da GPU.
    ///
    /// - Apenas [`ReferenciaObjeto::Decoracao`] pode virar suspeito (após 2 leituras seguidas
    ///   acima do limiar).
    /// - Chapas de móvel, ferragens e a posição 0 nunca viram suspeitos: apenas geram log de
    ///   diagnóstico e seguem normalmente.
    /// - Blocos ignorados nesta sessão não voltam a ser sugeridos.
    /// - Devolve os novos suspeitos promovidos nesta leitura.
    pub fn registrar_leitura_fusivel(
        &mut self,
        cena: &CenaVista,
        contadores: &[ContadoresObjetoGpu],
    ) -> Vec<SuspeitoDoRender> {
        // Remove eventuais suspeitos cujo bloco foi excluído do projeto.
        self.fusivel_render
            .suspeitos
            .retain(|s| self.projeto.obter(s.objeto).is_some());

        let mut decoracoes_estouradas: BTreeMap<Id<ObjetoMalha>, ContadoresObjetoGpu> =
            BTreeMap::new();

        // A regra do limiar vale para o que aconteceu desde a leitura anterior, não para o total
        // acumulado (senão um pico isolado vira suspeito na leitura seguinte).
        let janela =
            janela_entre_leituras(self.fusivel_render.ultima_leitura.as_deref(), contadores);
        self.fusivel_render.ultima_leitura = Some(contadores.to_vec());

        for (id_usize, &c) in janela.iter().enumerate() {
            if !estourou_limiar_fusivel(c) {
                continue;
            }
            let id = id_usize as u32;
            if id == 0 {
                let msg = format!(
                    "Fusível do render: {} amostras inválidas e {} de brilho anômalo no raio primário/sem objeto (ignorado).",
                    c.invalidas, c.brilho_anomalo
                );
                eprintln!("[fusível do render] {msg}");
                self.fusivel_render.diagnostico_nao_decoracao.push(msg);
                continue;
            }
            let Some(obj_vista) = cena.objeto_por_id(id) else {
                continue;
            };
            match obj_vista.referencia {
                ReferenciaObjeto::Decoracao { malha } if self.e_do_arquiteto(malha) => {
                    // O modelo do arquiteto nunca vira suspeito: a conferência depende dele.
                    let msg = format!(
                        "Fusível do render: '{}' (modelo do arquiteto, não decorativo) teve {} inválidas e {} de brilho anômalo em {} amostras (não vira suspeito).",
                        obj_vista.nome, c.invalidas, c.brilho_anomalo, c.tocadas
                    );
                    eprintln!("[fusível do render] {msg}");
                    self.fusivel_render.diagnostico_nao_decoracao.push(msg);
                }
                ReferenciaObjeto::Decoracao { malha } => {
                    let entrada = decoracoes_estouradas.entry(malha).or_default();
                    entrada.invalidas = entrada.invalidas.saturating_add(c.invalidas);
                    entrada.brilho_anomalo =
                        entrada.brilho_anomalo.saturating_add(c.brilho_anomalo);
                    entrada.tocadas = entrada.tocadas.saturating_add(c.tocadas);
                }
                ReferenciaObjeto::Chapa { .. }
                | ReferenciaObjeto::Ferragem { .. }
                | ReferenciaObjeto::FerragemDesenhada { .. }
                | ReferenciaObjeto::Bancada { .. }
                | ReferenciaObjeto::Parede { .. }
                | ReferenciaObjeto::Abertura { .. }
                | ReferenciaObjeto::Pilar { .. }
                | ReferenciaObjeto::Viga { .. }
                | ReferenciaObjeto::Laje { .. }
                | ReferenciaObjeto::Cobertura { .. }
                | ReferenciaObjeto::Piso { .. }
                | ReferenciaObjeto::Forro { .. }
                | ReferenciaObjeto::Ponto { .. }
                | ReferenciaObjeto::Escada { .. }
                | ReferenciaObjeto::ModeloLivre { .. } => {
                    let msg = format!(
                        "Fusível do render: '{}' (não decorativo) teve {} inválidas e {} de brilho anômalo em {} amostras (não vira suspeito).",
                        obj_vista.nome, c.invalidas, c.brilho_anomalo, c.tocadas
                    );
                    eprintln!("[fusível do render] {msg}");
                    self.fusivel_render.diagnostico_nao_decoracao.push(msg);
                }
            }
        }

        // Decorações que tinham contagem anterior mas não estouraram nesta leitura zeram.
        self.fusivel_render
            .leituras_seguidas
            .retain(|malha, _| decoracoes_estouradas.contains_key(malha));

        let mut novos = Vec::new();
        for (malha, c) in decoracoes_estouradas {
            if self.fusivel_render.ignorados.contains(&malha)
                || self
                    .fusivel_render
                    .suspeitos
                    .iter()
                    .any(|s| s.objeto == malha)
            {
                self.fusivel_render.leituras_seguidas.remove(&malha);
                continue;
            }
            let Some(obj_modelo) = self.projeto.obter(malha) else {
                self.fusivel_render.leituras_seguidas.remove(&malha);
                continue;
            };
            let seguidas = self
                .fusivel_render
                .leituras_seguidas
                .entry(malha)
                .or_insert(0);
            *seguidas = seguidas.saturating_add(1);
            if *seguidas >= LEITURAS_SEGUIDAS_FUSIVEL {
                let suspeito = SuspeitoDoRender {
                    objeto: malha,
                    nome: obj_modelo.nome.clone(),
                    ja_tinha_sido_liberado: obj_modelo.liberado_pela_pessoa,
                    invalidas: c.invalidas,
                    brilho_anomalo: c.brilho_anomalo,
                    tocadas: c.tocadas,
                };
                self.fusivel_render.leituras_seguidas.remove(&malha);
                self.fusivel_render.suspeitos.push(suspeito.clone());
                novos.push(suspeito);
            }
        }
        novos
    }

    /// Ação **"Isolar este bloco"**: coloca o suspeito em quarentena com código `B19` ("erro no
    /// render"), passando pela transação de desfazer/refazer.
    pub fn isolar_suspeito_do_render(
        &mut self,
        objeto: Id<ObjetoMalha>,
    ) -> Result<(), ErroQuarentena> {
        self.por_em_quarentena(objeto, vec![Codigo::B19.rotulo().to_owned()])?;
        self.fusivel_render.suspeitos.retain(|s| s.objeto != objeto);
        self.fusivel_render.leituras_seguidas.remove(&objeto);
        Ok(())
    }

    /// Ação **"Ignorar"**: remove o bloco da lista de suspeitos (volta a renderizar com ele) e
    /// marca para não sugerir novamente nesta sessão.
    pub fn ignorar_suspeito_do_render(&mut self, objeto: Id<ObjetoMalha>) -> bool {
        let antes = self.fusivel_render.suspeitos.len();
        self.fusivel_render.suspeitos.retain(|s| s.objeto != objeto);
        self.fusivel_render.leituras_seguidas.remove(&objeto);
        self.fusivel_render.ignorados.insert(objeto);
        self.fusivel_render.suspeitos.len() != antes
    }

    /// Aviso exibido antes de salvar uma imagem final quando há suspeitos não resolvidos.
    pub fn aviso_exportacao_suspeitos(&self) -> Option<String> {
        let suspeitos = &self.fusivel_render.suspeitos;
        if suspeitos.is_empty() {
            return None;
        }
        if suspeitos.len() == 1 {
            Some(format!(
                "O bloco {} causou erro de luz e ficará de fora da imagem exportada.",
                suspeitos[0].nome
            ))
        } else {
            let nomes: Vec<&str> = suspeitos.iter().map(|s| s.nome.as_str()).collect();
            Some(format!(
                "Os blocos {} causaram erro de luz e ficarão de fora da imagem exportada.",
                nomes.join(", ")
            ))
        }
    }

    /// Prepara a cena para exportação de imagem final: se houver suspeitos não resolvidos,
    /// devolve a cena sem esses blocos e o aviso correspondente para exibir antes de salvar.
    /// Saem também os pontos técnicos, a referência do arquiteto (o modelo do arquiteto não vai para a imagem)
    /// e as texturas que só eles usavam (a placa reparte um orçamento fixo entre as texturas da lista).
    pub fn preparar_cena_para_exportacao(&self, cena: &CenaVista) -> (CenaVista, Option<String>) {
        let aviso = self.aviso_exportacao_suspeitos();
        // A referência do arquiteto não é decoração do projeto: sai da imagem e dos passes para IA, sem aviso.
        let mut excluidos = self.objetos_excluidos_pelo_fusivel();
        excluidos.extend(self.projeto.malhas_do_arquiteto());
        // Os marcadores dos pontos técnicos são só de vista: não entram na exportação para a IA.
        let pontos: BTreeSet<u32> = cena
            .objetos
            .iter()
            .filter(|o| matches!(o.referencia, ReferenciaObjeto::Ponto { .. }))
            .map(|o| o.id)
            .collect();
        // Primeiro os pontos (pelos ids da cena atual); depois as decorações, que se acham pela
        // referência e não pelo id, já que cada filtragem renumera os ids.
        let cena_exportacao = cena
            .sem_objetos_ids(&pontos)
            .sem_decoracoes(&excluidos)
            .sem_texturas_soltas();
        (cena_exportacao, aviso)
    }
}

#[cfg(test)]
mod testes_da_janela {
    use super::*;

    fn c(invalidas: u32, brilho_anomalo: u32, tocadas: u32) -> ContadoresObjetoGpu {
        ContadoresObjetoGpu {
            invalidas,
            brilho_anomalo,
            tocadas,
        }
    }

    #[test]
    fn sem_leitura_anterior_a_janela_e_a_leitura_inteira() {
        let atual = [c(3, 1, 40)];
        assert_eq!(janela_entre_leituras(None, &atual), atual.to_vec());
    }

    #[test]
    fn a_janela_e_a_diferenca_entre_leituras_acumuladas() {
        let anterior = [c(10, 2, 1000)];
        let atual = [c(12, 2, 1500)];
        assert_eq!(
            janela_entre_leituras(Some(&anterior), &atual),
            vec![c(2, 0, 500)]
        );
    }

    #[test]
    fn tocadas_que_da_a_volta_nao_e_recomeco() {
        // `tocadas` passou de u32::MAX e voltou ao começo: a janela é a diferença com wrapping
        // (501 + 1000 = 1501), e não a leitura inteira. Sem `invalidas` novas, a janela não tem
        // nada a acusar.
        let anterior = [c(50, 0, u32::MAX - 500)];
        let atual = [c(50, 0, 1000)];
        assert_eq!(
            janela_entre_leituras(Some(&anterior), &atual),
            vec![c(0, 0, 1501)]
        );
        assert!(!estourou_limiar_fusivel(
            janela_entre_leituras(Some(&anterior), &atual)[0]
        ));
    }

    #[test]
    fn tocadas_pequena_que_cai_e_recomeco_da_gpu() {
        // Uma conta que estava baixa e caiu é a GPU zerada: a leitura atual vale inteira.
        let anterior = [c(5, 0, 900)];
        let atual = [c(1, 0, 10)];
        assert_eq!(
            janela_entre_leituras(Some(&anterior), &atual),
            atual.to_vec()
        );
    }

    #[test]
    fn invalidas_que_caem_sao_recomeco_mesmo_com_tocadas_dando_a_volta() {
        let anterior = [c(50, 0, u32::MAX - 500)];
        let atual = [c(1, 0, 1000)];
        assert_eq!(
            janela_entre_leituras(Some(&anterior), &atual),
            atual.to_vec()
        );
    }
}
