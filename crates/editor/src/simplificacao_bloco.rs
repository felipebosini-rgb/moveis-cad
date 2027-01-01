//! Simplificação de blocos importados com prévia antes/depois (etapa Q8c).
//!
//! Reaproveita o simplificador QEM determinístico de [`vista3d::simplificacao`] para reduzir
//! malhas pesadas em níveis pré-definidos (25%, 50%, 75%) em segundo plano, com progresso e
//! cancelamento, medindo o erro máximo real em milímetros (Hausdorff por amostragem combinado
//! com o erro do colapso).
//!
//! # Regras de negócio
//!
//! - **Bloqueio quando quase não alivia:** se a redução real ficar abaixo de 10% do pedido
//!   (por exemplo, folhagem com triângulos soltos ou malha de dupla face soldada onde pediu 50% e
//!   reduziu menos de 5%), a prévia marca `quase_nao_alivia = true` com a mensagem exata
//!   [`MENSAGEM_QUASE_NAO_ALIVIA`] e [`Sessao::aplicar_simplificacao_do_bloco`] /
//!   [`Sessao::aplicar_simplificacao_do_recurso`] recusam aplicar.
//! - **Limite de deformação por malha:** nenhuma malha sai mais de [`limite_de_deformacao_mm`] do
//!   lugar. A redução pedida é uma meta: a malha que não chega a ela sem passar do limite para
//!   antes, e a que não tem o que tirar (uma caixa de 12 triângulos) fica como veio. Sem isso, num
//!   ambiente inteiro as peças simples perdiam os mesmos 50% que as densas e saíam deformadas.
//! - **Aplicação:** grava nova versão limpa em GLB compacto pelo Q3
//!   ([`importador::escrita_glb::escrever_glb`]) e atualiza os blocos via `trocar_recurso`
//!   registrando o arquivo recebido em `arquivo_original` (regra da troca de recurso), tudo numa
//!   única transação de desfazer/refazer.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;

use importador::candidatas::Triangulo;
use importador::cena::{Cena, Malha, No};
use importador::{Acompanhamento, Progresso};
use inspecao::RegrasDeInspecao;
use modelo::{ChaveDoLaudo, Id, ObjetoMalha, Recurso};
use vista3d::simplificacao::{
    AMOSTRAS_DA_MEDIDA, ERRO_MAXIMO_RELATIVO, FATIA_DE_COLAPSOS, Parada, Simplificador,
    medir_desvio_cancelavel,
};
use vista3d::{CenaVista, ChaveCena, MalhaMundo, ReferenciaObjeto, partes_da_importada};

use crate::recurso_arquivo::hash_sha256;
use crate::sessao::{ArquivosDoRecurso, ErroQuarentena, Sessao};

/// Mensagem exata exibida quando a simplificação reduz menos de 10% do pedido.
pub const MENSAGEM_QUASE_NAO_ALIVIA: &str = "Este bloco quase não fica mais leve";

/// Fração mínima do pedido que precisa ser reduzida para permitir a aplicação (10% do pedido).
pub const LIMIAR_FRACAO_DO_PEDIDO: f64 = 0.10;

/// Teto da deformação de uma malha, em mm, por maior que ela seja. Uma chapa fina soldada na mesma
/// malha de uma peça grande ainda pode afinar até este tanto; a chapa em malha própria, reta ou
/// inclinada, fica em 10% da espessura (`limite_da_malha_mm`).
pub const DEFORMACAO_MAXIMA_MM: f64 = 5.0;

/// Fração do lado mais fino da malha que a deformação pode alcançar.
const FRACAO_DO_LADO_MAIS_FINO: f64 = 0.1;

/// Lado menor que isto (mm) é de malha plana: não há espessura a proteger.
const LADO_SEM_ESPESSURA_MM: f64 = 0.01;

/// Quanto uma malha de caixa `lados_mm` pode se deformar ao simplificar: o menor entre 2% da
/// diagonal ([`ERRO_MAXIMO_RELATIVO`], o mesmo dos níveis de detalhe da vista), 10% do lado mais
/// fino e [`DEFORMACAO_MAXIMA_MM`].
pub fn limite_de_deformacao_mm(lados_mm: [f64; 3]) -> f64 {
    if !lados_mm.iter().all(|l| l.is_finite()) {
        return 0.0;
    }
    let diagonal = lados_mm.iter().map(|l| l * l).sum::<f64>().sqrt();
    let mais_fino = lados_mm
        .into_iter()
        .filter(|l| *l > LADO_SEM_ESPESSURA_MM)
        .fold(f64::INFINITY, f64::min);
    (ERRO_MAXIMO_RELATIVO * diagonal)
        .min(FRACAO_DO_LADO_MAIS_FINO * mais_fino)
        .min(DEFORMACAO_MAXIMA_MM)
}

/// Em quantas direções de face a espessura da malha é medida (as de maior área).
const DIRECOES_DA_ESPESSURA: usize = 16;

/// [`limite_de_deformacao_mm`] da malha, com a espessura medida também na direção das faces dela: a
/// chapa inclinada nos próprios vértices tem a caixa grande nos três lados e continua fina.
fn limite_da_malha_mm(malha: &MalhaMundo) -> f64 {
    // Só os vértices em uso: um vértice solto aumentaria a caixa e afrouxaria o limite.
    let mut em_uso = vec![false; malha.posicoes.len()];
    for i in malha.triangulos.iter().flatten() {
        em_uso[*i as usize] = true;
    }
    let extensao = |d: [f64; 3]| {
        let (menor, maior) = malha
            .posicoes
            .iter()
            .zip(&em_uso)
            .filter(|(_, usado)| **usado)
            .map(|(p, _)| p[0] * d[0] + p[1] * d[1] + p[2] * d[2])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                (a.min(x), b.max(x))
            });
        maior - menor
    };
    let limite = limite_de_deformacao_mm([
        extensao([1.0, 0.0, 0.0]),
        extensao([0.0, 1.0, 0.0]),
        extensao([0.0, 0.0, 1.0]),
    ]);
    let mais_fino = direcoes_das_faces(malha)
        .into_iter()
        .map(extensao)
        .filter(|l| *l > LADO_SEM_ESPESSURA_MM)
        .fold(f64::INFINITY, f64::min);
    limite.min(FRACAO_DO_LADO_MAIS_FINO * mais_fino)
}

/// As direções (unitárias, sem sentido) para onde está virada a maior área da malha. Direções quase
/// iguais contam juntas, e vale a do maior triângulo delas.
fn direcoes_das_faces(malha: &MalhaMundo) -> Vec<[f64; 3]> {
    // Por direção arredondada: área somada, maior triângulo e a direção dele.
    let mut grupos: BTreeMap<[i32; 3], (f64, f64, [f64; 3])> = BTreeMap::new();
    for t in &malha.triangulos {
        let [a, b, c] = t.map(|i| malha.posicoes[i as usize]);
        let (u, v): ([f64; 3], [f64; 3]) = (
            std::array::from_fn(|e| b[e] - a[e]),
            std::array::from_fn(|e| c[e] - a[e]),
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let area = n.iter().map(|x| x * x).sum::<f64>().sqrt();
        if !area.is_finite() || area <= 0.0 {
            continue;
        }
        let d = n.map(|x| x / area);
        let mut chave = d.map(|x| (x * 32.0).round() as i32);
        // As duas faces de uma chapa olham para lados opostos: é a mesma direção.
        if chave < [0; 3] {
            chave = chave.map(|x| -x);
        }
        let grupo = grupos.entry(chave).or_insert((0.0, 0.0, d));
        grupo.0 += area;
        if area > grupo.1 {
            (grupo.1, grupo.2) = (area, d);
        }
    }
    let mut grupos: Vec<_> = grupos.into_values().collect();
    grupos.sort_by(|a, b| b.0.total_cmp(&a.0));
    grupos.truncate(DIRECOES_DA_ESPESSURA);
    grupos.into_iter().map(|g| g.2).collect()
}

/// Quantidade de consultas de distância por lote na medição de desvio cancelável.
const LOTE_MEDIDA_DESVIO: usize = 8_192;

/// Níveis de redução disponíveis na tela de simplificação de blocos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NivelDeReducao {
    /// Redução de 25% dos triângulos (mantém 75%).
    Leve25,
    /// Redução de 50% dos triângulos (mantém 50%).
    Media50,
    /// Redução de 75% dos triângulos (mantém 25%).
    Forte75,
}

impl NivelDeReducao {
    /// Os três níveis em ordem crescente de redução.
    pub const TODOS: [Self; 3] = [Self::Leve25, Self::Media50, Self::Forte75];

    /// Fração de triângulos a remover (`0.25`, `0.50`, `0.75`).
    pub const fn fracao_reducao(self) -> f64 {
        match self {
            Self::Leve25 => 0.25,
            Self::Media50 => 0.50,
            Self::Forte75 => 0.75,
        }
    }

    /// Fração de triângulos a manter (`0.75`, `0.50`, `0.25`).
    pub const fn fracao_mantida(self) -> f64 {
        1.0 - self.fracao_reducao()
    }

    /// Percentual inteiro de redução (`25`, `50`, `75`).
    pub const fn percentual(self) -> u8 {
        match self {
            Self::Leve25 => 25,
            Self::Media50 => 50,
            Self::Forte75 => 75,
        }
    }

    /// Rótulo curto para botões/slider na interface.
    pub const fn rotulo(self) -> &'static str {
        match self {
            Self::Leve25 => "25%",
            Self::Media50 => "50%",
            Self::Forte75 => "75%",
        }
    }

    /// Índice discreto (0, 1, 2) para o controle da interface.
    pub const fn indice(self) -> usize {
        match self {
            Self::Leve25 => 0,
            Self::Media50 => 1,
            Self::Forte75 => 2,
        }
    }

    /// Converte um índice (0, 1, 2) em [`NivelDeReducao`], caindo em [`Self::Media50`] se fora.
    pub const fn de_indice(indice: usize) -> Self {
        match indice {
            0 => Self::Leve25,
            1 => Self::Media50,
            2 => Self::Forte75,
            _ => Self::Media50,
        }
    }
}

/// Resultado do cálculo de prévia de simplificação de um bloco.
#[derive(Clone, Debug)]
pub struct PreviaDeSimplificacao {
    /// Nível de redução pedido (25%, 50% ou 75%).
    pub nivel: NivelDeReducao,
    /// Cena simplificada pronta para prévia 3D e para gravação limpa via Q3.
    pub cena_simplificada: Cena,
    /// Total de triângulos visíveis antes da simplificação.
    pub triangulos_antes: u64,
    /// Total de triângulos visíveis depois da simplificação.
    pub triangulos_depois: u64,
    /// Fração de redução pedida (`0.25`, `0.50` ou `0.75`).
    pub reducao_pedida: f64,
    /// Fração de redução real obtida (`0.0..=1.0`).
    pub reducao_real: f64,
    /// Erro geométrico máximo estimado/medido em milímetros.
    pub erro_maximo_mm: f64,
    /// `true` quando a redução real ficou abaixo de 10% do pedido (bloqueia aplicação).
    pub quase_nao_alivia: bool,
    /// Mensagem de aviso para exibir na interface (`Some(MENSAGEM_QUASE_NAO_ALIVIA)` quando bloqueado).
    pub mensagem_aviso: Option<String>,
}

impl PreviaDeSimplificacao {
    /// `true` quando a simplificação produziu alívio suficiente para ser aplicada.
    pub fn pode_aplicar(&self) -> bool {
        !self.quase_nao_alivia
    }

    /// Erro máximo formatado em português (ex.: `"0,42 mm"` ou `"< 0,01 mm"`).
    pub fn texto_erro_mm(&self) -> String {
        formatar_erro_mm(self.erro_maximo_mm)
    }

    /// Monta a [`CenaVista`] da cena simplificada para exibição na prévia lado a lado.
    pub fn cena_vista_simplificada(&self) -> CenaVista {
        montar_cena_vista_de_previa(&self.cena_simplificada, None)
    }
}

/// Resultado de [`Sessao::aplicar_simplificacao_do_bloco`] e
/// [`Sessao::aplicar_simplificacao_do_recurso`].
#[derive(Clone, Debug, PartialEq)]
pub struct ResultadoSimplificacao {
    /// Novo recurso GLB limpo criado (ou reutilizado por hash).
    pub novo_recurso: Id<Recurso>,
    /// Quantidade de cópias ([`ObjetoMalha`]) atualizadas para o novo recurso.
    pub copias_atualizadas: usize,
    /// Partes ocultas ou em quarentena que deixaram de ser conferidas (a impressão não bate com a
    /// malha simplificada) e ficaram soltas: o bloco as desenha de novo, sem aviso sem isto.
    pub partes_soltas: usize,
    /// Triângulos visíveis antes da simplificação (por instância).
    pub triangulos_antes: u64,
    /// Triângulos visíveis depois da simplificação (por instância).
    pub triangulos_depois: u64,
    /// Fração real de redução obtida (`0.0..=1.0`).
    pub reducao_real: f64,
    /// Erro máximo em milímetros informado pela prévia.
    pub erro_maximo_mm: f64,
}

/// Alça de uma tarefa de cálculo de prévia de simplificação rodando em segundo plano.
pub struct TarefaDeSimplificacao {
    concluida: Arc<AtomicBool>,
    acomp: Acompanhamento,
    resposta: Receiver<Option<PreviaDeSimplificacao>>,
    alca: Option<JoinHandle<()>>,
}

impl TarefaDeSimplificacao {
    /// Inicia o cálculo da prévia de simplificação numa thread própria, usando `acomp` para
    /// progresso e cancelamento.
    pub fn iniciar(
        cena: Arc<Cena>,
        mm_por_unidade_sobrescrito: Option<f64>,
        nivel: NivelDeReducao,
        acomp: Acompanhamento,
    ) -> Self {
        let concluida = Arc::new(AtomicBool::new(false));
        let concluida_thread = Arc::clone(&concluida);
        let acomp_thread = acomp.clone();
        let (enviar, resposta) = mpsc::channel();
        let alca = std::thread::Builder::new()
            .name("simplificacao-bloco".into())
            .spawn(move || {
                let resultado = calcular_previa_simplificacao(
                    &cena,
                    mm_por_unidade_sobrescrito,
                    nivel,
                    &acomp_thread,
                );
                let _ = enviar.send(resultado);
                concluida_thread.store(true, Ordering::Release);
            })
            .ok();
        Self {
            concluida,
            acomp,
            resposta,
            alca,
        }
    }

    /// Pede o cancelamento da simplificação em curso.
    pub fn cancelar(&self) {
        self.acomp.cancelar();
    }

    /// `true` se o cancelamento já foi pedido.
    pub fn cancelando(&self) -> bool {
        self.acomp.cancelado()
    }

    /// `true` quando a thread terminou (com resultado ou cancelada).
    pub fn concluida(&self) -> bool {
        self.concluida.load(Ordering::Acquire)
    }

    /// Progresso atual da tarefa (etapa, rótulo e fração).
    pub fn progresso(&self) -> Progresso {
        self.acomp.progresso()
    }

    /// Consulta não-bloqueante do resultado:
    /// - `None`: ainda calculando;
    /// - `Some(Some(previa))`: concluído com prévia pronta;
    /// - `Some(None)`: cancelado ou interrompido.
    pub fn tentar_receber(&self) -> Option<Option<PreviaDeSimplificacao>> {
        match self.resposta.try_recv() {
            Ok(res) => Some(res),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }

    /// Aguarda o término da thread e devolve a prévia (`None` se cancelada).
    pub fn aguardar(mut self) -> Option<PreviaDeSimplificacao> {
        if let Some(alca) = self.alca.take() {
            let _ = alca.join();
        }
        self.resposta.recv().ok().flatten()
    }
}

/// Formata um erro geométrico em milímetros em português com vírgula decimal.
pub fn formatar_erro_mm(erro_mm: f64) -> String {
    if !erro_mm.is_finite() || erro_mm <= 0.0 {
        return "0,00 mm".to_owned();
    }
    if erro_mm < 0.01 {
        return "< 0,01 mm".to_owned();
    }
    if erro_mm >= 100.0 {
        format!("{erro_mm:.0} mm")
    } else if erro_mm >= 10.0 {
        format!("{erro_mm:.1} mm").replace('.', ",")
    } else {
        format!("{erro_mm:.2} mm").replace('.', ",")
    }
}

/// Monta uma [`CenaVista`] isolada de `cena` para renderizar nas vistas de prévia antes/depois.
pub fn montar_cena_vista_de_previa(
    cena: &Cena,
    mm_por_unidade_sobrescrito: Option<f64>,
) -> CenaVista {
    let cena_escalada;
    let cena_ref = match mm_por_unidade_sobrescrito {
        Some(u) if u.is_finite() && u > 0.0 && (u - cena.mm_por_unidade).abs() > 1e-12 => {
            let mut copia = cena.clone();
            copia.mm_por_unidade = u;
            cena_escalada = copia;
            &cena_escalada
        }
        _ => cena,
    };

    let mut vista = CenaVista::vazia();
    for parte in partes_da_importada(cena_ref) {
        let nome = cena_ref
            .nos
            .get(parte.parte.no)
            .and_then(|n| n.nome.clone())
            .unwrap_or_default();
        vista.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome,
            parte.malha,
        );
    }
    vista
}

/// Calcula a prévia de simplificação de `cena` para `nivel`, respeitando progresso e cancelamento
/// em `acomp`.
///
/// Função pura e determinística: mesma entrada produz sempre a mesma cena simplificada, contagem
/// de triângulos e erro máximo em mm. Devolve `None` se `acomp.cancelado()` for acionado.
pub fn calcular_previa_simplificacao(
    cena: &Cena,
    mm_por_unidade_sobrescrito: Option<f64>,
    nivel: NivelDeReducao,
    acomp: &Acompanhamento,
) -> Option<PreviaDeSimplificacao> {
    if acomp.cancelado() {
        return None;
    }

    let mm_por_unidade = mm_por_unidade_sobrescrito
        .filter(|u| u.is_finite() && *u > 0.0)
        .unwrap_or(cena.mm_por_unidade);
    let mm_por_unidade = if mm_por_unidade.is_finite() && mm_por_unidade > 0.0 {
        mm_por_unidade
    } else {
        1.0
    };

    // Identifica nós visíveis (mesma regra de B15 usada por `escrita_glb`).
    let mut oculto = vec![false; cena.nos.len()];
    for (idx, no) in cena.nos.iter().enumerate() {
        let pai_oculto = no.pai.and_then(|p| oculto.get(p).copied()).unwrap_or(false);
        if pai_oculto || no_esta_oculto(no) {
            oculto[idx] = true;
        }
    }

    // Mapeia cada malha usada por nós visíveis à maior escala linear em mm entre suas instâncias.
    let mut escalas_por_malha: BTreeMap<usize, f64> = BTreeMap::new();
    let mut triangulos_antes = 0u64;
    for (idx, no) in cena.nos.iter().enumerate() {
        if oculto[idx] {
            continue;
        }
        let Some(m) = no.malha else {
            continue;
        };
        let Some(malha) = cena.malhas.get(m) else {
            continue;
        };
        triangulos_antes = triangulos_antes.saturating_add(malha.triangulos.len() as u64);
        let escala_no = fator_escala_matriz(&no.matriz_global) * mm_por_unidade;
        let escala_valida = if escala_no.is_finite() && escala_no > 1e-12 {
            escala_no
        } else {
            mm_por_unidade
        };
        escalas_por_malha
            .entry(m)
            .and_modify(|atual| *atual = atual.max(escala_valida))
            .or_insert(escala_valida);
    }

    let mut cena_simplificada = cena.clone();
    cena_simplificada.mm_por_unidade = mm_por_unidade;

    let malhas_para_processar: Vec<(usize, f64)> = escalas_por_malha.into_iter().collect();
    let total_malhas = malhas_para_processar.len();
    let mut erro_maximo_mm = 0.0f64;
    let mut malhas_alteradas: BTreeSet<usize> = BTreeSet::new();

    acomp.rotulo(&format!("Simplificando bloco ({})", nivel.rotulo()));

    for (ordem, (idx_malha, escala_mm)) in malhas_para_processar.into_iter().enumerate() {
        if acomp.cancelado() {
            return None;
        }
        let inicio_trecho = ordem as f64 / total_malhas.max(1) as f64;
        let fim_trecho = (ordem + 1) as f64 / total_malhas.max(1) as f64;
        let meio_trecho = inicio_trecho + 0.70 * (fim_trecho - inicio_trecho);

        let malha_orig = &cena.malhas[idx_malha];
        let n_orig = malha_orig.triangulos.len();
        if n_orig <= 4 {
            continue;
        }

        let alvo_do = |n: NivelDeReducao| {
            ((n_orig as f64) * n.fracao_mantida())
                .round()
                .clamp(4.0, n_orig as f64) as usize
        };
        let alvo = alvo_do(nivel);
        if alvo >= n_orig {
            continue;
        }

        let (malha_mm, aparencias_com_uv) =
            importador_para_malha_mundo(malha_orig, &cena.materiais, escala_mm);
        let orig_validos = malha_mm.triangulos.len();
        if orig_validos <= 4 || alvo >= orig_validos {
            continue;
        }

        acomp.trecho(inicio_trecho, meio_trecho);
        acomp.etapa(
            "Simplificando malha",
            orig_validos.saturating_sub(alvo) as u64,
        );

        let limite_mm = limite_da_malha_mm(&malha_mm);
        let mut simp = Simplificador::novo(&malha_mm);
        let a_remover = simp.triangulos_originais().saturating_sub(alvo);
        // Guarda a malha em cada nível até o pedido: se o mais forte deformar demais, vale o anterior,
        // e pedir mais redução nunca alivia menos.
        let mut candidatas: Vec<(MalhaMundo, f64)> = Vec::new();
        let mut menor = orig_validos;
        for etapa in NivelDeReducao::TODOS
            .into_iter()
            .filter(|n| n.indice() <= nivel.indice())
        {
            loop {
                if acomp.cancelado() {
                    return None;
                }
                let parada = simp.avancar(alvo_do(etapa), limite_mm, FATIA_DE_COLAPSOS);
                let removidos = simp
                    .triangulos_originais()
                    .saturating_sub(simp.triangulos_vivos());
                acomp.avancar(removidos.min(a_remover) as u64);
                if parada != Parada::Orcamento {
                    break;
                }
            }
            if simp.triangulos_vivos() < menor {
                menor = simp.triangulos_vivos();
                candidatas.push((simp.extrair(), simp.erro_mm()));
            }
        }

        if acomp.cancelado() {
            return None;
        }

        // O desvio medido manda: vale a malha mais leve que não passa do limite.
        acomp.trecho(meio_trecho, fim_trecho);
        let mut escolhida = None;
        while let Some((saida_mm, erro_estimado)) = candidatas.pop() {
            acomp.etapa("Medindo erro geométrico", 100);
            let desvio_medido = medir_desvio_cancelavel(
                &malha_mm,
                &saida_mm,
                AMOSTRAS_DA_MEDIDA,
                LOTE_MEDIDA_DESVIO,
                || acomp.cancelado(),
                |feitas, total| {
                    if total > 0 {
                        acomp.avancar(((feitas as u64) * 100 / total as u64).min(100));
                    }
                },
            )?;
            let erro_malha = erro_estimado.max(desvio_medido);
            if erro_malha.is_finite() && erro_malha <= limite_mm * 1.0001 {
                escolhida = Some((saida_mm, erro_malha));
                break;
            }
        }
        let Some((saida_mm, erro_malha)) = escolhida else {
            continue;
        };
        erro_maximo_mm = erro_maximo_mm.max(erro_malha);

        let malha_nova = malha_mundo_para_importador(
            &saida_mm,
            malha_orig.nome.clone(),
            malha_orig.extras.clone(),
            escala_mm,
            &aparencias_com_uv,
        );
        cena_simplificada.malhas[idx_malha] = malha_nova;
        malhas_alteradas.insert(idx_malha);
    }

    if acomp.cancelado() {
        return None;
    }

    // Limpa medições de chapa/corpos obsoletas nos nós cujas malhas foram simplificadas.
    for no in &mut cena_simplificada.nos {
        if no.malha.is_some_and(|m| malhas_alteradas.contains(&m)) {
            no.candidata = None;
            no.corpos.clear();
        }
    }

    // Conta os triângulos visíveis após a simplificação.
    let mut triangulos_depois = 0u64;
    for (idx, no) in cena_simplificada.nos.iter().enumerate() {
        if oculto[idx] {
            continue;
        }
        if let Some(m) = no.malha
            && let Some(malha) = cena_simplificada.malhas.get(m)
        {
            triangulos_depois = triangulos_depois.saturating_add(malha.triangulos.len() as u64);
        }
    }

    let reducao_pedida = nivel.fracao_reducao();
    let reducao_real = if triangulos_antes > 0 {
        triangulos_antes.saturating_sub(triangulos_depois) as f64 / triangulos_antes as f64
    } else {
        0.0
    };
    let quase_nao_alivia =
        triangulos_antes == 0 || reducao_real < reducao_pedida * LIMIAR_FRACAO_DO_PEDIDO;
    let mensagem_aviso = quase_nao_alivia.then(|| MENSAGEM_QUASE_NAO_ALIVIA.to_owned());

    acomp.rotulo("");
    acomp.trecho(0.0, 1.0);
    acomp.etapa("", 0);

    Some(PreviaDeSimplificacao {
        nivel,
        cena_simplificada,
        triangulos_antes,
        triangulos_depois,
        reducao_pedida,
        reducao_real,
        erro_maximo_mm,
        quase_nao_alivia,
        mensagem_aviso,
    })
}

/// Verifica se o nó está marcado como oculto pelo SketchUp (`extras.skp.visivel == false`).
fn no_esta_oculto(no: &No) -> bool {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get("visivel"))
        .and_then(serde_json::Value::as_bool)
        == Some(false)
}

/// Maior fator de escala linear entre as 3 colunas da parte 3×3 da matriz 4×4 coluna-maior.
pub fn fator_escala_matriz(m: &[f64; 16]) -> f64 {
    let sx = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
    let sy = (m[4] * m[4] + m[5] * m[5] + m[6] * m[6]).sqrt();
    let sz = (m[8] * m[8] + m[9] * m[9] + m[10] * m[10]).sqrt();
    sx.max(sy).max(sz)
}

/// Chave determinística para soldagem exata de vértices (normaliza `-0.0` para `+0.0`).
fn chave_vertice(p: [f64; 3]) -> [u64; 3] {
    p.map(|v| {
        if v == 0.0 {
            0.0f64.to_bits()
        } else {
            v.to_bits()
        }
    })
}

/// Bit da aparência de um triângulo que marca pintura herdada (`uv_para_veio = false`, com UV). Vai
/// junto com o índice de material: o simplificador não funde triângulos de aparências diferentes,
/// então a marca sobrevive à redução (X7).
const APARENCIA_SEM_VEIO: u32 = 1 << 31;

/// Converte uma `importador::cena::Malha` para `vista3d::MalhaMundo` em milímetros, soldando
/// vértices idênticos de forma determinística e preservando índices de material em `aparencias`.
pub fn importador_para_malha_mundo(
    malha: &Malha,
    materiais: &[importador::cena::Material],
    escala_mm: f64,
) -> (MalhaMundo, Vec<bool>) {
    let mut posicoes: Vec<[f64; 3]> = Vec::new();
    let mut mapa_v: HashMap<[u64; 3], u32> = HashMap::new();
    let mut triangulos: Vec<[u32; 3]> = Vec::with_capacity(malha.triangulos.len());
    let mut cores: Vec<[u8; 4]> = Vec::with_capacity(malha.triangulos.len());
    let mut aparencias: Vec<u32> = Vec::with_capacity(malha.triangulos.len());

    let tem_algum_uv = malha.triangulos.iter().any(|t| t.uvs.is_some());
    let mut uvs: Vec<[[f32; 2]; 3]> = if tem_algum_uv {
        Vec::with_capacity(malha.triangulos.len())
    } else {
        Vec::new()
    };
    let mut aparencias_com_uv: Vec<bool> = vec![false; materiais.len() + 1];

    for t in &malha.triangulos {
        let mut ids = [0u32; 3];
        let mut valido = true;
        for (k, v) in t.posicoes.iter().enumerate() {
            let p = [v[0] * escala_mm, v[1] * escala_mm, v[2] * escala_mm];
            if !p.iter().all(|c| c.is_finite()) {
                valido = false;
                break;
            }
            let chave = chave_vertice(p);
            let idx = *mapa_v.entry(chave).or_insert_with(|| {
                let novo = posicoes.len() as u32;
                posicoes.push(p);
                novo
            });
            ids[k] = idx;
        }
        if !valido || ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            continue;
        }

        let base = t
            .material
            .filter(|&m| m < materiais.len())
            .map(|m| (m + 1) as u32)
            .unwrap_or(0);
        let sem_veio = t.uvs.is_some() && !t.uv_para_veio;
        let aparencia = if sem_veio {
            base | APARENCIA_SEM_VEIO
        } else {
            base
        };
        let cor = t
            .material
            .and_then(|m| materiais.get(m))
            .map(|mat| {
                [
                    (mat.cor_base[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (mat.cor_base[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (mat.cor_base[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (mat.opacidade.clamp(0.0, 1.0) * 255.0).round() as u8,
                ]
            })
            .unwrap_or([255, 255, 255, 255]);

        triangulos.push(ids);
        cores.push(cor);
        aparencias.push(aparencia);

        if tem_algum_uv {
            if let Some(u) = t.uvs {
                if let Some(slot) = aparencias_com_uv.get_mut(base as usize) {
                    *slot = true;
                }
                uvs.push([
                    [u[0][0] as f32, u[0][1] as f32],
                    [u[1][0] as f32, u[1][1] as f32],
                    [u[2][0] as f32, u[2][1] as f32],
                ]);
            } else {
                uvs.push([[0.0, 0.0]; 3]);
            }
        }
    }

    let malha_mundo = MalhaMundo {
        posicoes,
        triangulos,
        cores,
        aparencias,
        uvs,
        arestas: Vec::new(),
    };
    (malha_mundo, aparencias_com_uv)
}

/// Reconstrói uma `importador::cena::Malha` no espaço local original a partir do `MalhaMundo`
/// simplificado em milímetros.
pub fn malha_mundo_para_importador(
    malha: &MalhaMundo,
    nome: Option<String>,
    extras: Option<serde_json::Value>,
    escala_mm: f64,
    aparencias_com_uv: &[bool],
) -> Malha {
    let inv = 1.0 / escala_mm;
    let tem_uv = malha.uvs.len() == malha.triangulos.len() && !malha.uvs.is_empty();
    let mut triangulos = Vec::with_capacity(malha.triangulos.len());

    for (i, &[a, b, c]) in malha.triangulos.iter().enumerate() {
        let pa = malha.posicoes[a as usize];
        let pb = malha.posicoes[b as usize];
        let pc = malha.posicoes[c as usize];
        let posicoes = [
            [pa[0] * inv, pa[1] * inv, pa[2] * inv],
            [pb[0] * inv, pb[1] * inv, pb[2] * inv],
            [pc[0] * inv, pc[1] * inv, pc[2] * inv],
        ];
        let aparencia = malha.aparencia_do_triangulo(i);
        let sem_veio = aparencia & APARENCIA_SEM_VEIO != 0;
        let base = aparencia & !APARENCIA_SEM_VEIO;
        let material = base.checked_sub(1).map(|m| m as usize);
        let uvs = if tem_uv
            && aparencias_com_uv
                .get(base as usize)
                .copied()
                .unwrap_or(false)
        {
            let u = malha.uvs[i];
            Some([
                [f64::from(u[0][0]), f64::from(u[0][1])],
                [f64::from(u[1][0]), f64::from(u[1][1])],
                [f64::from(u[2][0]), f64::from(u[2][1])],
            ])
        } else {
            None
        };
        triangulos.push(Triangulo {
            posicoes,
            material,
            uvs,
            // A marca de pintura herdada vem da aparência (X7); sem UV não há veio a marcar.
            uv_para_veio: !sem_veio,
        });
    }

    Malha {
        nome,
        triangulos,
        extras,
    }
}

impl Sessao {
    /// Recupera `(cena_original, mm_por_unidade_sobrescrito, nome_do_bloco)` para abrir a prévia
    /// de simplificação de um recurso compartilhado (por exemplo, a partir do painel Peso do projeto).
    /// A cena é a da sessão, compartilhada (`Arc::clone`, sem copiar).
    pub fn cena_do_recurso_para_simplificar(
        &self,
        recurso: Id<Recurso>,
    ) -> Option<(Arc<Cena>, Option<f64>, String)> {
        if self
            .projeto()
            .malhas()
            .iter()
            .any(|(id, m)| m.recurso == recurso && self.e_do_arquiteto(id))
        {
            return None;
        }
        let (_, primeiro) = self
            .projeto()
            .malhas()
            .iter()
            .find(|(_, m)| m.recurso == recurso)?;
        let cena = Arc::clone(
            self.cenas_importadas()
                .get(&ChaveCena::do_objeto(primeiro))?,
        );
        Some((cena, primeiro.mm_por_unidade, primeiro.nome.clone()))
    }

    /// Recupera `(cena_original, mm_por_unidade_sobrescrito, nome_do_bloco)` para abrir a prévia
    /// de simplificação de um bloco específico. A cena é a da sessão, compartilhada (sem copiar).
    pub fn cena_do_bloco_para_simplificar(
        &self,
        objeto: Id<ObjetoMalha>,
    ) -> Option<(Arc<Cena>, Option<f64>, String)> {
        if self.e_do_arquiteto(objeto) {
            return None;
        }
        let obj = self.projeto().obter(objeto)?;
        let cena = Arc::clone(self.cenas_importadas().get(&ChaveCena::do_objeto(obj))?);
        Some((cena, obj.mm_por_unidade, obj.nome.clone()))
    }

    /// Inicia em segundo plano o cálculo de prévia de simplificação para um bloco específico.
    pub fn iniciar_previa_simplificacao_do_bloco(
        &self,
        objeto: Id<ObjetoMalha>,
        nivel: NivelDeReducao,
        acomp: Acompanhamento,
    ) -> Result<TarefaDeSimplificacao, ErroQuarentena> {
        let obj = self
            .projeto()
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?;
        let cena = self
            .cenas_importadas()
            .get(&ChaveCena::do_objeto(obj))
            .ok_or_else(|| {
                ErroQuarentena::Invalido(
                    "o modelo deste bloco não está carregado na sessão".to_owned(),
                )
            })?;
        let cena = Arc::clone(cena);
        Ok(TarefaDeSimplificacao::iniciar(
            cena,
            obj.mm_por_unidade,
            nivel,
            acomp,
        ))
    }

    /// Inicia em segundo plano o cálculo de prévia de simplificação para todas as cópias de um
    /// recurso compartilhado.
    pub fn iniciar_previa_simplificacao_do_recurso(
        &self,
        recurso: Id<Recurso>,
        nivel: NivelDeReducao,
        acomp: Acompanhamento,
    ) -> Result<TarefaDeSimplificacao, ErroQuarentena> {
        let (cena, mm_por_unidade, _) = self
            .cena_do_recurso_para_simplificar(recurso)
            .ok_or(ErroQuarentena::Inexistente)?;
        Ok(TarefaDeSimplificacao::iniciar(
            cena,
            mm_por_unidade,
            nivel,
            acomp,
        ))
    }

    /// Aplica uma [`PreviaDeSimplificacao`] em um bloco importado: gera a versão limpa via Q3
    /// (`escrever_glb`), troca o recurso registrando o arquivo recebido em `arquivo_original`, tudo
    /// numa única transação de desfazer/refazer.
    ///
    /// Recusa com [`MENSAGEM_QUASE_NAO_ALIVIA`] quando `previa.quase_nao_alivia` for `true`. É a
    /// sequência de [`Sessao::pedido_de_simplificacao_do_bloco`], [`PedidoDeSimplificacao::calcular`]
    /// e [`Sessao::aplicar_simplificacao`].
    pub fn aplicar_simplificacao_do_bloco(
        &mut self,
        objeto: Id<ObjetoMalha>,
        previa: &PreviaDeSimplificacao,
    ) -> Result<ResultadoSimplificacao, ErroQuarentena> {
        let pedido = self.pedido_de_simplificacao_do_bloco(objeto, previa.clone())?;
        let versao = pedido.calcular()?;
        self.aplicar_simplificacao(pedido, versao)
    }

    /// Aplica uma [`PreviaDeSimplificacao`] em todas as cópias que compartilham `recurso`, numa
    /// única transação de desfazer/refazer, registrando o arquivo recebido em `arquivo_original`.
    ///
    /// Recusa com [`MENSAGEM_QUASE_NAO_ALIVIA`] quando `previa.quase_nao_alivia` for `true`.
    pub fn aplicar_simplificacao_do_recurso(
        &mut self,
        recurso: Id<Recurso>,
        previa: &PreviaDeSimplificacao,
    ) -> Result<ResultadoSimplificacao, ErroQuarentena> {
        let pedido = self.pedido_de_simplificacao_do_recurso(recurso, previa.clone())?;
        let versao = pedido.calcular()?;
        self.aplicar_simplificacao(pedido, versao)
    }

    /// O pedido de aplicar a prévia num bloco: copia o bloco como está, para a aplicação conferir
    /// que ele não mudou. Faz as recusas de quem pede (somente leitura, quarentena, pouco alívio).
    pub fn pedido_de_simplificacao_do_bloco(
        &self,
        objeto: Id<ObjetoMalha>,
        previa: PreviaDeSimplificacao,
    ) -> Result<PedidoDeSimplificacao, ErroQuarentena> {
        let recurso = self
            .projeto()
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?
            .recurso;
        self.pedido_de_simplificacao(recurso, &[objeto], previa, false)
    }

    /// O pedido de aplicar a prévia em todas as cópias de `recurso` (ver
    /// [`Sessao::pedido_de_simplificacao_do_bloco`]).
    pub fn pedido_de_simplificacao_do_recurso(
        &self,
        recurso: Id<Recurso>,
        previa: PreviaDeSimplificacao,
    ) -> Result<PedidoDeSimplificacao, ErroQuarentena> {
        let objetos: Vec<Id<ObjetoMalha>> = self
            .projeto()
            .malhas()
            .iter()
            .filter(|(_, m)| m.recurso == recurso)
            .map(|(id, _)| id)
            .collect();
        self.pedido_de_simplificacao(recurso, &objetos, previa, true)
    }

    fn pedido_de_simplificacao(
        &self,
        recurso_antigo: Id<Recurso>,
        objetos: &[Id<ObjetoMalha>],
        previa: PreviaDeSimplificacao,
        todas_as_copias: bool,
    ) -> Result<PedidoDeSimplificacao, ErroQuarentena> {
        self.recusar_se_do_arquiteto(objetos)?;
        if self.somente_leitura() {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        if objetos.is_empty() {
            return Err(ErroQuarentena::Inexistente);
        }
        // Simplificar não tira partes da quarentena (só a pessoa tira o isolamento): com alguma
        // parte isolada, recusa e manda tirar antes.
        let isoladas: usize = objetos
            .iter()
            .filter_map(|&id| self.projeto().obter(id))
            .map(|o| o.partes_em_quarentena.len())
            .sum();
        if isoladas > 0 {
            let texto = if isoladas == 1 {
                "há 1 parte em quarentena; tire o isolamento dela antes de simplificar".to_owned()
            } else {
                format!(
                    "há {isoladas} partes em quarentena; tire o isolamento delas antes de simplificar"
                )
            };
            return Err(ErroQuarentena::Invalido(format!(
                "Não simplifico este bloco: {texto}."
            )));
        }
        if previa.quase_nao_alivia {
            return Err(ErroQuarentena::Invalido(
                MENSAGEM_QUASE_NAO_ALIVIA.to_owned(),
            ));
        }
        let mut blocos = Vec::with_capacity(objetos.len());
        for &id in objetos {
            let copia = self
                .projeto()
                .obter(id)
                .ok_or(ErroQuarentena::Inexistente)?
                .clone();
            blocos.push((id, copia));
        }
        Ok(PedidoDeSimplificacao {
            recurso_antigo,
            blocos,
            previa,
            todas_as_copias,
        })
    }

    /// Grava no projeto uma simplificação já calculada ([`PedidoDeSimplificacao::calcular`]), numa
    /// única transação. Recusa, sem gravar nada, se algum bloco do pedido mudou desde que o pedido
    /// começou: a pessoa mexeu nele enquanto o cálculo rodava.
    pub fn aplicar_simplificacao(
        &mut self,
        pedido: PedidoDeSimplificacao,
        versao: VersaoSimplificada,
    ) -> Result<ResultadoSimplificacao, ErroQuarentena> {
        if self.somente_leitura() {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        if pedido
            .blocos
            .iter()
            .any(|(id, copia)| self.projeto().obter(*id) != Some(copia))
        {
            return Err(ErroQuarentena::Invalido(
                "um dos blocos mudou enquanto a simplificação era calculada; nada foi alterado. Tente de novo.".to_owned(),
            ));
        }
        // No pedido de todas as cópias, uma cópia criada (ou apagada) durante o cálculo não recebe o
        // resultado: recusa, como para um bloco que mudou.
        if pedido.todas_as_copias
            && crate::peso::copias_do_recurso(self.projeto(), pedido.recurso_antigo)
                != pedido.blocos.iter().map(|(id, _)| *id).collect()
        {
            return Err(ErroQuarentena::Invalido(
                "as cópias do bloco mudaram enquanto a simplificação era calculada; nada foi alterado. Tente de novo.".to_owned(),
            ));
        }
        let PedidoDeSimplificacao {
            recurso_antigo,
            blocos,
            previa,
            ..
        } = pedido;
        let VersaoSimplificada {
            glb_bytes,
            cena_limpa,
            hash,
            nova_chave,
            novo_laudo,
        } = versao;
        let primeiro = blocos
            .first()
            .map(|(_, copia)| copia.nome.clone())
            .ok_or(ErroQuarentena::Inexistente)?;
        let nome_base = self
            .projeto()
            .obter(recurso_antigo)
            .and_then(|r| {
                std::path::Path::new(&r.nome_original)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_owned)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| primeiro.clone());
        let nome_glb = format!("{nome_base}.glb");

        // Guarda os bytes do novo recurso GLB e do novo laudo na sessão antes da transação.
        self.registrar_arquivo_de_recurso(
            hash.clone(),
            ArquivosDoRecurso {
                nome_arquivo: nome_glb.clone(),
                extensao_do_formato: "glb".to_owned(),
                principal: glb_bytes.into(),
                externos: BTreeMap::new(),
            },
        );
        let _ = self.registrar_laudo(&nova_chave, &novo_laudo);

        // Reutiliza recurso idêntico por hash se já existir na tabela; senão cria na transação.
        let recurso_existente = self
            .projeto()
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == hash && r.extensao == "glb")
            .map(|(id, _)| id);

        let objetos_vec: Vec<Id<ObjetoMalha>> = blocos.iter().map(|(id, _)| *id).collect();
        let titulo = if objetos_vec.len() == 1 {
            format!("Simplificar {primeiro} ({})", previa.nivel.rotulo())
        } else {
            format!(
                "Simplificar {primeiro} ({} cópias, {})",
                objetos_vec.len(),
                previa.nivel.rotulo()
            )
        };
        let nome_original_tx = nome_glb;
        let hash_tx = hash;

        let (novo_recurso, copias_atualizadas, partes_soltas) = self.passo_unico(
            |sessao| -> Result<(Id<Recurso>, usize, usize), ErroQuarentena> {
                let id_novo = match recurso_existente {
                    Some(id) => id,
                    None => {
                        let (id_rec, registro) = sessao
                            .executar_transacao_peso(&titulo, move |tx| {
                                Ok(tx.inserir(Recurso {
                                    nome_original: nome_original_tx.clone(),
                                    extensao: "glb".to_owned(),
                                    hash: hash_tx.clone(),
                                }))
                            })
                            .map_err(ErroQuarentena::Projeto)?;
                        sessao.finalizar_transacao_peso_sem_deselecionar(registro);
                        id_rec
                    }
                };

                // Registra a cena limpa na sessão antes de trocar o recurso das cópias.
                sessao.registrar_cena_importada(ChaveCena::nova(id_novo, None), cena_limpa);

                // Troca o recurso das cópias; o arquivo recebido segue em `arquivo_original`.
                let mut atualizadas = 0usize;
                let mut soltas = 0usize;
                for &id_obj in &objetos_vec {
                    let contar_partes = |s: &Sessao| {
                        s.projeto()
                            .obter(id_obj)
                            .map_or(0, |o| o.partes_ocultas.len() + o.partes_em_quarentena.len())
                    };
                    let antes = contar_partes(sessao);
                    sessao.trocar_recurso_registrando_arquivo(
                        id_obj,
                        id_novo,
                        Some(nova_chave.clone()),
                        modelo::TRECHO_MALHA_SIMPLIFICADA,
                    )?;
                    soltas += antes.saturating_sub(contar_partes(sessao));
                    atualizadas += 1;
                }
                Ok((id_novo, atualizadas, soltas))
            },
        )?;

        let mut mensagem = format!(
            "Bloco {primeiro} simplificado: {} → {} triângulos (erro máximo: {})",
            previa.triangulos_antes,
            previa.triangulos_depois,
            previa.texto_erro_mm(),
        );
        if partes_soltas > 0 {
            mensagem.push_str(&format!(
                "; {} (a simplificação não confere mais a impressão)",
                texto_partes_soltas(partes_soltas)
            ));
        }
        self.definir_mensagem(mensagem);

        Ok(ResultadoSimplificacao {
            novo_recurso,
            copias_atualizadas,
            partes_soltas,
            triangulos_antes: previa.triangulos_antes,
            triangulos_depois: previa.triangulos_depois,
            reducao_real: previa.reducao_real,
            erro_maximo_mm: previa.erro_maximo_mm,
        })
    }
}

/// O pedido de aplicar uma prévia de simplificação: o recurso e os blocos que o usam, como estavam
/// quando o pedido começou, e a prévia. Não guarda referência à sessão, então a versão limpa
/// ([`PedidoDeSimplificacao::calcular`]) pode ser gerada numa thread de trabalho.
#[derive(Debug)]
pub struct PedidoDeSimplificacao {
    recurso_antigo: Id<Recurso>,
    blocos: Vec<(Id<ObjetoMalha>, ObjetoMalha)>,
    previa: PreviaDeSimplificacao,
    /// Pedido de todas as cópias do recurso (e não de um bloco): a aplicação confere as cópias.
    todas_as_copias: bool,
}

/// A versão limpa de uma simplificação já calculada: o GLB, a cena relida, o hash e o laudo.
#[derive(Debug)]
pub struct VersaoSimplificada {
    glb_bytes: Vec<u8>,
    cena_limpa: Cena,
    hash: String,
    nova_chave: ChaveDoLaudo,
    novo_laudo: inspecao::Laudo,
}

impl PedidoDeSimplificacao {
    /// Gera a versão limpa: escreve a cena simplificada em GLB (Q3), relê e reexamina. Não toca na
    /// sessão.
    pub fn calcular(&self) -> Result<VersaoSimplificada, ErroQuarentena> {
        let glb_bytes = importador::escrita_glb::escrever_glb(&self.previa.cena_simplificada)
            .map_err(|e| ErroQuarentena::Invalido(e.to_string()))?;
        let cena_limpa =
            crate::importacao::reler_versao_limpa(&glb_bytes, &Acompanhamento::default()).map_err(
                |e| ErroQuarentena::Invalido(format!("erro ao reler GLB simplificado: {e}")),
            )?;
        let hash = hash_sha256(&glb_bytes);
        let regras = RegrasDeInspecao::padrao();
        let novo_laudo = inspecao::inspecionar(&cena_limpa, &regras);
        let nova_chave = ChaveDoLaudo {
            hash_recurso: hash.clone(),
            mm_por_unidade: cena_limpa.mm_por_unidade,
            versao_regras: regras.versao,
        };
        Ok(VersaoSimplificada {
            glb_bytes,
            cena_limpa,
            hash,
            nova_chave,
            novo_laudo,
        })
    }
}

/// Diz quantas partes ocultas a simplificação deixou soltas (com o plural certo).
fn texto_partes_soltas(n: usize) -> String {
    if n == 1 {
        "1 parte oculta ficou solta e volta a aparecer".to_owned()
    } else {
        format!("{n} partes ocultas ficaram soltas e voltam a aparecer")
    }
}

#[cfg(test)]
mod testes {
    use super::texto_partes_soltas;

    /// R11: o plural da mensagem de partes soltas está certo ("1 parte", "2 partes").
    #[test]
    fn partes_soltas_usam_o_plural_certo() {
        assert_eq!(
            texto_partes_soltas(1),
            "1 parte oculta ficou solta e volta a aparecer"
        );
        assert_eq!(
            texto_partes_soltas(2),
            "2 partes ocultas ficaram soltas e voltam a aparecer"
        );
    }
}

#[cfg(test)]
mod testes_do_limite {
    use super::*;

    /// Chapa de 800 x 2000 x 6 mm, girada `graus` em X e depois em Z nos próprios vértices.
    fn chapa(graus: f64) -> MalhaMundo {
        let (s, c) = graus.to_radians().sin_cos();
        let posicoes = (0..8)
            .map(|i| {
                let p = [
                    if i & 1 == 0 { 0.0 } else { 800.0 },
                    if i & 2 == 0 { 0.0 } else { 2000.0 },
                    if i & 4 == 0 { 0.0 } else { 6.0 },
                ];
                let p = [p[0], c * p[1] - s * p[2], s * p[1] + c * p[2]];
                [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]]
            })
            .collect();
        MalhaMundo {
            posicoes,
            triangulos: vec![
                [0, 2, 3],
                [0, 3, 1],
                [4, 5, 7],
                [4, 7, 6],
                [0, 1, 5],
                [0, 5, 4],
                [2, 6, 7],
                [2, 7, 3],
                [0, 4, 6],
                [0, 6, 2],
                [1, 3, 7],
                [1, 7, 5],
            ],
            ..MalhaMundo::default()
        }
    }

    #[test]
    fn a_chapa_inclinada_e_tao_protegida_quanto_a_reta() {
        for graus in [0.0, 10.0, 30.0, 45.0, 77.0, 90.0] {
            let limite = limite_da_malha_mm(&chapa(graus));
            assert!((limite - 0.6).abs() < 1e-6, "{limite} mm a {graus} graus");
        }
    }

    #[test]
    fn vertice_solto_nao_afrouxa_o_limite() {
        let mut m = chapa(0.0);
        m.posicoes = m.posicoes.iter().map(|p| p.map(|x| x / 100.0)).collect();
        let antes = limite_da_malha_mm(&m);
        m.posicoes.push([9_000.0; 3]);
        assert_eq!(limite_da_malha_mm(&m), antes);
    }

    #[test]
    fn malha_vazia_ou_plana_nao_quebra() {
        assert_eq!(limite_da_malha_mm(&MalhaMundo::default()), 0.0);
        // Uma folha inclinada, sem espessura: só os 2% da diagonal e o teto valem.
        let mut folha = chapa(45.0);
        folha.triangulos.truncate(2);
        assert_eq!(limite_da_malha_mm(&folha), DEFORMACAO_MAXIMA_MM);
    }
}
