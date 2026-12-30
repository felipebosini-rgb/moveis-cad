//! Objetos de obra do Modo Arquitetura (etapa B3 da fase B): laje, pilar, viga e ponto técnico.
//!
//! Cada ação é uma transação (um passo de desfazer) e invalida a cena 3D. Os valores chegam em
//! milímetros e as recusas saem em português. As regras finas (contorno simples, aberturas dentro
//! da laje, ponto dentro do cômodo, vão dentro da parede) são do `modelo`: aqui se confere o que
//! a tela precisa dizer com clareza antes de gravar. Escada e cobertura ficam para a etapa B3b.

use modelo::{
    ApoioDoPonto, Fase, Id, Laje, Nivel, PerfilPilar, Pilar, Ponto, PontoPlanta, TipoDePonto, Viga,
    ponto_no_poligono,
};

use super::Sessao;
use crate::planta::ponto_tecnico::{OndeFica, conferir_altura, onde_fica};
use crate::selecao::Item;

/// Dados de uma laje digitados na tela. `contorno` é o polígono externo na planta (mm), sem
/// repetir o primeiro ponto no fim; `elevacao_topo` é a cota da face de cima em relação ao piso
/// do nível; `espessura` vai para baixo a partir dela.
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDeLaje {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub contorno: Vec<PontoPlanta>,
    pub elevacao_topo: f64,
    pub espessura: f64,
}

/// Dados de um pilar digitados na tela (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDePilar {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub perfil: PerfilPilar,
    pub elevacao_base: f64,
    pub altura: f64,
}

/// Dados de uma viga digitados na tela (mm). `inicio` e `fim` são os extremos do eixo na planta;
/// `elevacao_base` é a cota da face de baixo da viga em relação ao piso do nível.
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDeViga {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub largura: f64,
    pub altura: f64,
    pub elevacao_base: f64,
}

/// Dados de um ponto técnico digitados na tela. `altura` em mm acima do piso do nível; `None`
/// quer dizer "A DEFINIR" e nunca é preenchida sozinha.
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDePonto {
    pub tipo: TipoDePonto,
    pub apoio: ApoioDoPonto,
    pub altura: Option<f64>,
    pub circuito: Option<String>,
    pub observacao: String,
}

/// Onde fica o ponto de instalação, como o painel o mostra: na parede (posição ao longo dela, em
/// mm), ou no piso ou no forro do cômodo (X e Y na planta, em mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LugarDoPonto {
    NaParede { posicao: f64 },
    NoPiso { x: f64, y: f64 },
    NoForro { x: f64, y: f64 },
}

/// Os valores do ponto que o painel "Propriedades do ponto" mostra e muda. A parede, o lado e o
/// cômodo do apoio não mudam aqui, nem a fase e as etiquetas.
#[derive(Clone, Debug, PartialEq)]
pub struct PropriedadesDoPonto {
    pub tipo: TipoDePonto,
    pub lugar: LugarDoPonto,
    /// Altura em mm acima do piso do nível; `None` quer dizer "A DEFINIR".
    pub altura: Option<f64>,
    /// Circuito; vazio quer dizer que o ponto não tem circuito.
    pub circuito: String,
    pub observacao: String,
    /// Potência em watts; só vale nos tipos que têm (ver [`tipo_tem_potencia`]). `None` é sem potência.
    pub potencia_w: Option<u32>,
    /// Letras de comando (a luz tem uma; o interruptor, até três), em minúsculas.
    pub comandos: Vec<String>,
}

/// Se o tipo tem potência em watts no painel: tomadas (TB, TM, TA, TUE), luz (LT, LP, AR) e AC.
pub fn tipo_tem_potencia(tipo: TipoDePonto) -> bool {
    matches!(
        tipo,
        TipoDePonto::TomadaBaixa
            | TipoDePonto::TomadaMedia
            | TipoDePonto::TomadaAlta
            | TipoDePonto::TomadaDeUsoEspecifico
            | TipoDePonto::LuzDeTeto
            | TipoDePonto::LuzDeParede
            | TipoDePonto::Arandela
            | TipoDePonto::ArCondicionado
    )
}

/// Quantas letras de comando o tipo leva: uma na luz (LT, LP, AR), três no interruptor e nenhuma no resto.
pub fn letras_do_tipo(tipo: TipoDePonto) -> usize {
    match tipo {
        TipoDePonto::LuzDeTeto | TipoDePonto::LuzDeParede | TipoDePonto::Arandela => 1,
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo => 3,
        _ => 0,
    }
}

const MENSAGEM_DA_POTENCIA: &str = "A potência é um número inteiro de watts, de 1 a 100000.";

/// Lê a potência digitada. Vazio ou só espaços é `None`; aceita "100", " 100 ", "100 W" e "100w".
pub fn ler_potencia(texto: &str) -> Result<Option<u32>, String> {
    let limpo = texto.trim();
    if limpo.is_empty() {
        return Ok(None);
    }
    let sem_unidade = match limpo.strip_suffix(['w', 'W']) {
        Some(antes) => antes.trim_end(),
        None => limpo,
    };
    let so_digitos = !sem_unidade.is_empty() && sem_unidade.bytes().all(|b| b.is_ascii_digit());
    match sem_unidade.parse::<u32>() {
        Ok(w) if so_digitos && (1..=100_000).contains(&w) => Ok(Some(w)),
        _ => Err(MENSAGEM_DA_POTENCIA.to_owned()),
    }
}

/// Lê as letras de comando digitadas, separadas por vírgula, ponto e vírgula ou espaço, em minúsculas.
/// `quantas` é o máximo do tipo. Ex.: "A, b" dá ["a", "b"]; "" dá [].
pub fn ler_letras(texto: &str, quantas: usize) -> Result<Vec<String>, String> {
    let pedacos: Vec<String> = texto
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(str::to_owned)
        .collect();
    conferir_letras(pedacos, quantas)
}

/// As regras de [`ler_letras`] para uma lista já separada (as letras gravadas no ponto). Pedaço vazio
/// é ignorado; o resto é passado a minúsculas e conferido.
fn conferir_letras(pedacos: Vec<String>, quantas: usize) -> Result<Vec<String>, String> {
    let pedacos: Vec<String> = pedacos
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(|p| p.to_lowercase())
        .collect();
    if quantas == 0 {
        return if pedacos.is_empty() {
            Ok(pedacos)
        } else {
            Err("Este tipo não tem letras.".to_owned())
        };
    }
    if pedacos.len() > quantas {
        return Err(match quantas {
            1 => "Uma luz tem uma letra só.".to_owned(),
            _ => "O interruptor tem no máximo 3 teclas.".to_owned(),
        });
    }
    if pedacos.iter().any(|p| {
        !(1..=2).contains(&p.chars().count()) || !p.chars().all(|c| c.is_ascii_lowercase())
    }) {
        return Err("Cada letra tem de uma a duas letras, de a a z.".to_owned());
    }
    for (i, p) in pedacos.iter().enumerate() {
        if pedacos[..i].contains(p) {
            return Err(format!("A letra «{p}» está repetida."));
        }
    }
    Ok(pedacos)
}

fn nome_valido(nome: &str, o_que: &str) -> Result<String, String> {
    let limpo = nome.trim();
    if limpo.is_empty() {
        Err(format!("Informe o nome: {o_que} não pode ficar vazio."))
    } else {
        Ok(limpo.to_owned())
    }
}

fn positivo(valor: f64, o_que: &str) -> Result<(), String> {
    if valor.is_finite() && valor > 0.0 {
        Ok(())
    } else {
        Err(format!("{o_que} precisa ser um número maior que zero."))
    }
}

fn finito(valor: f64, o_que: &str) -> Result<(), String> {
    if valor.is_finite() {
        Ok(())
    } else {
        Err(format!("{o_que} precisa ser um número."))
    }
}

fn validar_laje(dados: &DadosDeLaje) -> Result<String, String> {
    let nome = nome_valido(&dados.nome, "o nome da laje")?;
    if dados.contorno.len() < 3 {
        return Err("A laje precisa de pelo menos três pontos no contorno.".into());
    }
    if dados
        .contorno
        .iter()
        .any(|p| !p.x.is_finite() || !p.y.is_finite())
    {
        return Err("As coordenadas do contorno da laje precisam ser números.".into());
    }
    finito(dados.elevacao_topo, "A cota da laje")?;
    positivo(dados.espessura, "A espessura da laje")?;
    Ok(nome)
}

/// R6: a faixa de espessura da laje (80 a 400 mm), a mesma do modelo (`Tx::inserir_laje` e
/// `Projeto::lajes_fora_da_faixa`).
fn checar_faixa_da_laje(espessura: f64) -> Result<(), String> {
    if (modelo::ESPESSURA_LAJE_MIN_MM..=modelo::ESPESSURA_LAJE_MAX_MM).contains(&espessura) {
        Ok(())
    } else {
        Err(format!(
            "A espessura da laje precisa estar entre {:.0} e {:.0} mm.",
            modelo::ESPESSURA_LAJE_MIN_MM,
            modelo::ESPESSURA_LAJE_MAX_MM
        ))
    }
}

fn validar_pilar(dados: &DadosDePilar) -> Result<String, String> {
    let nome = nome_valido(&dados.nome, "o nome do pilar")?;
    match dados.perfil {
        PerfilPilar::Retangular {
            centro,
            largura,
            profundidade,
            angulo_graus,
        } => {
            finito(centro.x, "A posição X do pilar")?;
            finito(centro.y, "A posição Y do pilar")?;
            positivo(largura, "A largura do pilar")?;
            positivo(profundidade, "A profundidade do pilar")?;
            finito(angulo_graus, "O ângulo do pilar")?;
        }
        PerfilPilar::Circular { centro, raio } => {
            finito(centro.x, "A posição X do pilar")?;
            finito(centro.y, "A posição Y do pilar")?;
            positivo(raio, "O raio do pilar")?;
        }
    }
    finito(dados.elevacao_base, "A cota da base do pilar")?;
    positivo(dados.altura, "A altura do pilar")?;
    Ok(nome)
}

fn validar_viga(dados: &DadosDeViga) -> Result<String, String> {
    let nome = nome_valido(&dados.nome, "o nome da viga")?;
    finito(dados.inicio.x, "O início da viga")?;
    finito(dados.inicio.y, "O início da viga")?;
    finito(dados.fim.x, "O fim da viga")?;
    finito(dados.fim.y, "O fim da viga")?;
    let comprimento = (dados.fim.x - dados.inicio.x).hypot(dados.fim.y - dados.inicio.y);
    if comprimento <= 0.0 {
        return Err("A viga precisa ter comprimento: início e fim estão no mesmo ponto.".into());
    }
    positivo(dados.largura, "A largura da viga")?;
    positivo(dados.altura, "A altura da viga")?;
    finito(dados.elevacao_base, "A cota da face de baixo da viga")?;
    Ok(nome)
}

fn validar_ponto(dados: &DadosDePonto) -> Result<(), String> {
    if let Some(altura) = dados.altura
        && (!altura.is_finite() || altura < 0.0)
    {
        return Err("A altura do ponto precisa ser um número igual ou maior que zero.".into());
    }
    match dados.apoio {
        ApoioDoPonto::Parede { posicao, .. } => {
            if !posicao.is_finite() || posicao < 0.0 {
                return Err("A posição do ponto na parede precisa ser zero ou maior.".into());
            }
        }
        ApoioDoPonto::Forro { ponto, .. } | ApoioDoPonto::Piso { ponto, .. } => {
            finito(ponto.x, "A posição X do ponto")?;
            finito(ponto.y, "A posição Y do ponto")?;
        }
    }
    Ok(())
}

/// O apoio com o lugar digitado. Só vale se o lugar é da mesma espécie que o apoio atual (parede,
/// piso ou forro): o painel não move o ponto de um apoio para outro. A parede, o lado e o cômodo
/// ficam como estão.
fn apoio_com_o_lugar(atual: ApoioDoPonto, lugar: LugarDoPonto) -> Result<ApoioDoPonto, String> {
    match (atual, lugar) {
        (
            ApoioDoPonto::Parede {
                parede,
                lado_referencia,
                ..
            },
            LugarDoPonto::NaParede { posicao },
        ) => Ok(ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        }),
        (ApoioDoPonto::Piso { comodo, .. }, LugarDoPonto::NoPiso { x, y }) => {
            Ok(ApoioDoPonto::Piso {
                comodo,
                ponto: PontoPlanta::novo(x, y),
            })
        }
        (ApoioDoPonto::Forro { comodo, .. }, LugarDoPonto::NoForro { x, y }) => {
            Ok(ApoioDoPonto::Forro {
                comodo,
                ponto: PontoPlanta::novo(x, y),
            })
        }
        _ => Err("O ponto não muda de apoio pelo painel: apague e marque de novo.".into()),
    }
}

/// Se o tipo pode ficar no apoio: o mesmo critério de `apoio_do_clique`.
fn tipo_cabe_no_apoio(tipo: TipoDePonto, apoio: &ApoioDoPonto) -> bool {
    matches!(
        (onde_fica(tipo), apoio),
        (OndeFica::SoParede, ApoioDoPonto::Parede { .. })
            | (
                OndeFica::ParedeOuPiso,
                ApoioDoPonto::Parede { .. } | ApoioDoPonto::Piso { .. }
            )
            | (OndeFica::SoForro, ApoioDoPonto::Forro { .. })
            | (OndeFica::SoPiso, ApoioDoPonto::Piso { .. })
    )
}

/// Como a mensagem diz onde o apoio está: "na parede", "no piso" ou "no forro".
fn onde_do_apoio(apoio: &ApoioDoPonto) -> &'static str {
    match apoio {
        ApoioDoPonto::Parede { .. } => "na parede",
        ApoioDoPonto::Piso { .. } => "no piso",
        ApoioDoPonto::Forro { .. } => "no forro",
    }
}

impl Sessao {
    /// Cria uma laje no nível indicado.
    pub fn criar_laje(&mut self, dados: DadosDeLaje) -> Result<Id<Laje>, String> {
        let nome = validar_laje(&dados)?;
        checar_faixa_da_laje(dados.espessura)?;
        if !self.projeto.niveis().contem(dados.nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Criar laje", |tx| {
                Ok(tx.inserir(Laje {
                    nome,
                    nivel: dados.nivel,
                    ambiente: None,
                    material: None,
                    contorno: dados.contorno,
                    aberturas: Vec::new(),
                    elevacao_topo: dados.elevacao_topo,
                    espessura: dados.espessura,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
        })?;
        self.mensagem = "Laje criada.".into();
        Ok(id)
    }

    /// Troca os dados de uma laje existente (contorno, cota, espessura e nome).
    pub fn editar_laje(&mut self, laje: Id<Laje>, dados: DadosDeLaje) -> Result<(), String> {
        let nome = validar_laje(&dados)?;
        if !self.projeto.niveis().contem(dados.nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        if !self.projeto.lajes().contem(laje) {
            return Err("Essa laje não existe mais.".into());
        }
        // Uma laje antiga, fora da faixa, pode ser editada sem mudar a espessura (o aviso já saiu
        // ao abrir); mudando a espessura, vale a faixa.
        let espessura_atual = self.projeto.lajes().obter(laje).map(|l| l.espessura);
        if espessura_atual != Some(dados.espessura) {
            checar_faixa_da_laje(dados.espessura)?;
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar laje", |tx| {
                tx.alterar(laje, |l| {
                    l.nome = nome;
                    l.nivel = dados.nivel;
                    l.contorno = dados.contorno;
                    l.elevacao_topo = dados.elevacao_topo;
                    l.espessura = dados.espessura;
                })
            })
        })?;
        self.mensagem = "Laje salva.".into();
        Ok(())
    }

    /// Remove uma laje.
    pub fn remover_laje(&mut self, laje: Id<Laje>) -> Result<(), String> {
        if !self.projeto.lajes().contem(laje) {
            return Err("Essa laje não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Remover laje", |tx| tx.remover(laje).map(|_| ()))
        })?;
        self.tirar_da_selecao_o_apagado();
        self.mensagem = "Laje removida.".into();
        Ok(())
    }

    /// Cria um pilar no nível indicado.
    pub fn criar_pilar(&mut self, dados: DadosDePilar) -> Result<Id<Pilar>, String> {
        let nome = validar_pilar(&dados)?;
        if !self.projeto.niveis().contem(dados.nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Criar pilar", |tx| {
                Ok(tx.inserir(Pilar {
                    nome,
                    nivel: dados.nivel,
                    ambiente: None,
                    material: None,
                    perfil: dados.perfil,
                    elevacao_base: dados.elevacao_base,
                    altura: dados.altura,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
        })?;
        self.mensagem = "Pilar criado.".into();
        Ok(id)
    }

    /// Troca os dados de um pilar existente.
    pub fn editar_pilar(&mut self, pilar: Id<Pilar>, dados: DadosDePilar) -> Result<(), String> {
        let nome = validar_pilar(&dados)?;
        if !self.projeto.niveis().contem(dados.nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        if !self.projeto.pilares().contem(pilar) {
            return Err("Esse pilar não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar pilar", |tx| {
                tx.alterar(pilar, |p| {
                    p.nome = nome;
                    p.nivel = dados.nivel;
                    p.perfil = dados.perfil;
                    p.elevacao_base = dados.elevacao_base;
                    p.altura = dados.altura;
                })
            })
        })?;
        self.mensagem = "Pilar salvo.".into();
        Ok(())
    }

    /// Remove um pilar.
    pub fn remover_pilar(&mut self, pilar: Id<Pilar>) -> Result<(), String> {
        if !self.projeto.pilares().contem(pilar) {
            return Err("Esse pilar não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Remover pilar", |tx| tx.remover(pilar).map(|_| ()))
        })?;
        self.tirar_da_selecao_o_apagado();
        self.mensagem = "Pilar removido.".into();
        Ok(())
    }

    /// Cria uma viga no nível indicado.
    pub fn criar_viga(&mut self, dados: DadosDeViga) -> Result<Id<Viga>, String> {
        let nome = validar_viga(&dados)?;
        if !self.projeto.niveis().contem(dados.nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Criar viga", |tx| {
                Ok(tx.inserir(Viga {
                    nome,
                    nivel: dados.nivel,
                    ambiente: None,
                    material: None,
                    inicio: dados.inicio,
                    fim: dados.fim,
                    largura: dados.largura,
                    altura: dados.altura,
                    elevacao_base: dados.elevacao_base,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
        })?;
        self.mensagem = "Viga criada.".into();
        Ok(id)
    }

    /// Troca os dados de uma viga existente.
    pub fn editar_viga(&mut self, viga: Id<Viga>, dados: DadosDeViga) -> Result<(), String> {
        let nome = validar_viga(&dados)?;
        if !self.projeto.niveis().contem(dados.nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        if !self.projeto.vigas().contem(viga) {
            return Err("Essa viga não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar viga", |tx| {
                tx.alterar(viga, |v| {
                    v.nome = nome;
                    v.nivel = dados.nivel;
                    v.inicio = dados.inicio;
                    v.fim = dados.fim;
                    v.largura = dados.largura;
                    v.altura = dados.altura;
                    v.elevacao_base = dados.elevacao_base;
                })
            })
        })?;
        self.mensagem = "Viga salva.".into();
        Ok(())
    }

    /// Remove uma viga.
    pub fn remover_viga(&mut self, viga: Id<Viga>) -> Result<(), String> {
        if !self.projeto.vigas().contem(viga) {
            return Err("Essa viga não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Remover viga", |tx| tx.remover(viga).map(|_| ()))
        })?;
        self.tirar_da_selecao_o_apagado();
        self.mensagem = "Viga removida.".into();
        Ok(())
    }

    /// Cria um ponto técnico (tomada, interruptor, ponto de água etc.) apoiado numa parede, no
    /// piso ou no forro de um cômodo. O modelo confere se o apoio existe e está no lugar certo.
    pub fn criar_ponto(&mut self, dados: DadosDePonto) -> Result<Id<Ponto>, String> {
        validar_ponto(&dados)?;
        self.apoio_existe(&dados.apoio)?;
        let nome_do_tipo = dados.tipo.nome();
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Criar ponto", |tx| {
                Ok(tx.inserir(Ponto {
                    tipo: dados.tipo,
                    apoio: dados.apoio,
                    altura: dados.altura,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: dados.circuito,
                    observacao: dados.observacao,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
        })?;
        self.mensagem = format!("Ponto colocado: {nome_do_tipo}.");
        Ok(id)
    }

    /// Troca os dados de um ponto técnico existente. A potência e as letras não mudam aqui.
    pub fn editar_ponto(&mut self, ponto: Id<Ponto>, dados: DadosDePonto) -> Result<(), String> {
        self.editar_ponto_com(ponto, dados, None, None)
    }

    /// [`Sessao::editar_ponto`] com a potência e as letras: `None` não mexe no campo. Tudo numa
    /// transação ("Editar ponto"); a troca de tipo vem antes, e ela já tira o que o tipo novo não leva.
    fn editar_ponto_com(
        &mut self,
        ponto: Id<Ponto>,
        dados: DadosDePonto,
        potencia: Option<Option<u32>>,
        comandos: Option<Vec<String>>,
    ) -> Result<(), String> {
        validar_ponto(&dados)?;
        self.apoio_existe(&dados.apoio)?;
        if !self.projeto.pontos().contem(ponto) {
            return Err("Esse ponto não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar ponto", |tx| {
                tx.trocar_tipo_do_ponto(ponto, dados.tipo)?;
                tx.alterar(ponto, |p| {
                    p.apoio = dados.apoio;
                    p.altura = dados.altura;
                    p.circuito = dados.circuito;
                    p.observacao = dados.observacao;
                    if let Some(w) = potencia {
                        p.potencia_w = w;
                    }
                    if let Some(lista) = comandos {
                        p.comandos = lista;
                    }
                })
            })
        })?;
        self.mensagem = "Ponto salvo.".into();
        Ok(())
    }

    /// Os valores do ponto para o painel, ou `None` se ele não existe. Circuito ausente vira "".
    pub fn propriedades_do_ponto(&self, ponto: Id<Ponto>) -> Option<PropriedadesDoPonto> {
        let p = self.projeto.pontos().obter(ponto)?;
        let lugar = match p.apoio {
            ApoioDoPonto::Parede { posicao, .. } => LugarDoPonto::NaParede { posicao },
            ApoioDoPonto::Piso { ponto, .. } => LugarDoPonto::NoPiso {
                x: ponto.x,
                y: ponto.y,
            },
            ApoioDoPonto::Forro { ponto, .. } => LugarDoPonto::NoForro {
                x: ponto.x,
                y: ponto.y,
            },
        };
        Some(PropriedadesDoPonto {
            tipo: p.tipo,
            lugar,
            altura: p.altura,
            circuito: p.circuito.clone().unwrap_or_default(),
            observacao: p.observacao.clone(),
            potencia_w: p.potencia_w,
            comandos: p.comandos.clone(),
        })
    }

    /// Troca os valores de um ponto pelos do painel. Sem mudança, não cria passo de desfazer. Com
    /// mudança, é um passo só ("Editar ponto"). A altura se confere de novo se mudou a altura ou o
    /// lugar. Potência e letras valem pelo tipo novo: tipo sem potência ignora o valor do painel; letras
    /// acima do limite do tipo novo são recusadas, salvo quando o tipo mudou e a lista é a gravada (aí corta no limite).
    pub fn aplicar_propriedades_do_ponto(
        &mut self,
        ponto: Id<Ponto>,
        valores: PropriedadesDoPonto,
    ) -> Result<(), String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".into());
        }
        let Some((
            tipo_atual,
            apoio_atual,
            altura_atual,
            circuito_atual,
            observacao_atual,
            potencia_atual,
            comandos_atual,
        )) = self.projeto.pontos().obter(ponto).map(|p| {
            (
                p.tipo,
                p.apoio.clone(),
                p.altura,
                p.circuito.clone(),
                p.observacao.clone(),
                p.potencia_w,
                p.comandos.clone(),
            )
        })
        else {
            return Err("Esse ponto não existe mais.".into());
        };
        let apoio = apoio_com_o_lugar(apoio_atual.clone(), valores.lugar)?;
        if valores.tipo != tipo_atual && !tipo_cabe_no_apoio(valores.tipo, &apoio) {
            return Err(format!(
                "{} não fica {}: apague e marque de novo.",
                valores.tipo.nome(),
                onde_do_apoio(&apoio)
            ));
        }
        // Texto igual ao gravado fica como está, sem aparar; só o texto alterado é aparado e conferido.
        let circuito = if valores.circuito == circuito_atual.as_deref().unwrap_or("") {
            circuito_atual.clone()
        } else {
            let limpo = valores.circuito.trim();
            if limpo.chars().count() > 64 {
                return Err("O circuito pode ter no máximo 64 caracteres.".into());
            }
            (!limpo.is_empty()).then(|| limpo.to_owned())
        };
        let observacao = if valores.observacao == observacao_atual {
            observacao_atual.clone()
        } else {
            let limpa = valores.observacao.trim();
            if limpa.chars().count() > 500 {
                return Err("A observação pode ter no máximo 500 caracteres.".into());
            }
            limpa.to_owned()
        };
        match &apoio {
            ApoioDoPonto::Parede { posicao, .. } => {
                if !posicao.is_finite() || *posicao < 0.0 {
                    return Err("A posição do ponto na parede precisa ser zero ou maior.".into());
                }
            }
            ApoioDoPonto::Piso { ponto, .. } | ApoioDoPonto::Forro { ponto, .. } => {
                finito(ponto.x, "A posição X do ponto")?;
                finito(ponto.y, "A posição Y do ponto")?;
            }
        }
        self.apoio_existe(&apoio)?;
        // Potência e letras pelo tipo novo.
        let com_potencia = tipo_tem_potencia(valores.tipo);
        if com_potencia
            && valores
                .potencia_w
                .is_some_and(|w| !(1..=100_000).contains(&w))
        {
            return Err(MENSAGEM_DA_POTENCIA.into());
        }
        let potencia = com_potencia.then_some(valores.potencia_w);
        let limite = letras_do_tipo(valores.tipo);
        let comandos = if limite == 0 {
            None
        } else if valores.tipo == tipo_atual && valores.comandos == comandos_atual {
            // Lista e tipo iguais aos gravados: o painel não mexeu nas letras.
            None
        } else if valores.comandos == comandos_atual {
            // Só o tipo mudou: a lista gravada corta no limite do tipo novo.
            Some(
                comandos_atual
                    .iter()
                    .take(limite)
                    .cloned()
                    .collect::<Vec<String>>(),
            )
        } else {
            Some(conferir_letras(valores.comandos.clone(), limite)?)
        };
        let dados = DadosDePonto {
            tipo: valores.tipo,
            apoio,
            altura: valores.altura,
            circuito,
            observacao,
        };
        if dados.apoio != apoio_atual || dados.altura != altura_atual {
            conferir_altura(&self.projeto, &dados.apoio, dados.altura)?;
        }
        let mudou = dados.tipo != tipo_atual
            || dados.apoio != apoio_atual
            || dados.altura != altura_atual
            || dados.circuito != circuito_atual
            || dados.observacao != observacao_atual
            || potencia.is_some_and(|p| p != potencia_atual)
            || comandos.as_ref().is_some_and(|c| *c != comandos_atual);
        if !mudou {
            return Ok(());
        }
        self.editar_ponto_com(ponto, dados, potencia, comandos)
    }

    /// Remove um ponto técnico.
    pub fn remover_ponto(&mut self, ponto: Id<Ponto>) -> Result<(), String> {
        if !self.projeto.pontos().contem(ponto) {
            return Err("Esse ponto não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Remover ponto", |tx| tx.remover_ponto_em_cascata(ponto))
        })?;
        self.mensagem = "Ponto removido.".into();
        Ok(())
    }

    /// Tira da seleção o que a remoção acabou de apagar (laje, pilar ou viga).
    fn tirar_da_selecao_o_apagado(&mut self) {
        let projeto = &self.projeto;
        self.selecao.manter_so(|i| match i {
            Item::Pilar(p) => projeto.pilares().contem(p),
            Item::Viga(v) => projeto.vigas().contem(v),
            Item::Laje(l) => projeto.lajes().contem(l),
            _ => true,
        });
    }

    /// Recusa apoio que não existe mais (parede ou cômodo apagado), antes de chegar ao modelo.
    /// O resto (posição dentro da parede, ponto dentro do cômodo) o modelo confere.
    fn apoio_existe(&self, apoio: &ApoioDoPonto) -> Result<(), String> {
        match *apoio {
            ApoioDoPonto::Parede {
                parede, posicao, ..
            } => {
                let Some(p) = self.projeto.paredes().obter(parede) else {
                    return Err("Essa parede não existe mais.".into());
                };
                let comprimento = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
                if posicao > comprimento + 1e-6 {
                    return Err(format!(
                        "O ponto fica fora da parede: a posição passa do comprimento dela, {} mm.",
                        comprimento.round()
                    ));
                }
                Ok(())
            }
            ApoioDoPonto::Piso { comodo, ponto } | ApoioDoPonto::Forro { comodo, ponto } => {
                let Some(c) = self.projeto.comodos().obter(comodo) else {
                    return Err("Esse cômodo não existe mais.".into());
                };
                if !ponto_no_poligono(ponto, &c.contorno) {
                    return Err(format!(
                        "O ponto está fora do cômodo \"{}\". Ponha as coordenadas dentro dele.",
                        c.nome
                    ));
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use modelo::{
        CaminhoDoCano, Comodo, LadoReferencia, Parede, Projeto, SentidoDoCano, TrechoDoCano,
    };

    use super::*;
    use crate::sessao::AvisoAoAbrir;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn quadrado(lado: f64) -> Vec<PontoPlanta> {
        vec![pt(0.0, 0.0), pt(lado, 0.0), pt(lado, lado), pt(0.0, lado)]
    }

    /// Um nível com uma sala de 6 x 3 m com paredes, já com o cômodo detectado.
    /// Devolve a sessão, o nível, o cômodo e uma parede da sala.
    fn sessao_com_sala() -> (Sessao, Id<Nivel>, Id<Comodo>, Id<Parede>) {
        let mut projeto = Projeto::novo("Obra");
        let (nivel, _) = projeto
            .transacao("paredes", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(modelo::Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                for (a, b) in [
                    (pt(0.0, 0.0), pt(6000.0, 0.0)),
                    (pt(6000.0, 0.0), pt(6000.0, 3000.0)),
                    (pt(6000.0, 3000.0), pt(0.0, 3000.0)),
                    (pt(0.0, 3000.0), pt(0.0, 0.0)),
                ] {
                    tx.inserir(Parede {
                        ambiente: amb,
                        nivel: None,
                        inicio: a,
                        fim: b,
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        material_face_esquerda: None,
                        material_face_direita: None,
                        fase: Fase::Existente,
                        etiquetas: Vec::new(),
                    });
                }
                Ok(nivel)
            })
            .unwrap();
        let mut sessao = Sessao::com_projeto(projeto);
        assert_eq!(sessao.detectar_comodos_do_nivel(nivel).unwrap(), 1);
        let comodo = sessao.projeto().comodos().ids().next().unwrap();
        let parede = sessao.projeto().paredes().ids().next().unwrap();
        (sessao, nivel, comodo, parede)
    }

    fn laje(nivel: Id<Nivel>, contorno: Vec<PontoPlanta>) -> DadosDeLaje {
        DadosDeLaje {
            nome: "Laje do piso".into(),
            nivel,
            contorno,
            elevacao_topo: 0.0,
            espessura: 150.0,
        }
    }

    fn pilar(nivel: Id<Nivel>) -> DadosDePilar {
        DadosDePilar {
            nome: "P1".into(),
            nivel,
            perfil: PerfilPilar::Retangular {
                centro: pt(1000.0, 1000.0),
                largura: 150.0,
                profundidade: 300.0,
                angulo_graus: 0.0,
            },
            elevacao_base: 0.0,
            altura: 2700.0,
        }
    }

    fn viga(nivel: Id<Nivel>) -> DadosDeViga {
        DadosDeViga {
            nome: "V1".into(),
            nivel,
            inicio: pt(0.0, 500.0),
            fim: pt(6000.0, 500.0),
            largura: 150.0,
            altura: 400.0,
            elevacao_base: 2300.0,
        }
    }

    #[test]
    fn criar_editar_e_remover_laje_com_desfazer() {
        let (mut sessao, nivel, _, _) = sessao_com_sala();
        let id = sessao.criar_laje(laje(nivel, quadrado(6000.0))).unwrap();
        assert!(sessao.projeto().lajes().contem(id));
        sessao
            .editar_laje(
                id,
                DadosDeLaje {
                    espessura: 200.0,
                    ..laje(nivel, quadrado(6000.0))
                },
            )
            .unwrap();
        assert_eq!(sessao.projeto().lajes().obter(id).unwrap().espessura, 200.0);
        sessao.remover_laje(id).unwrap();
        assert!(!sessao.projeto().lajes().contem(id));
    }

    #[test]
    fn laje_recusa_contorno_curto_espessura_zero_e_nivel_inexistente() {
        let (mut sessao, nivel, _, _) = sessao_com_sala();
        let curto = laje(nivel, vec![pt(0.0, 0.0), pt(1.0, 0.0)]);
        assert!(sessao.criar_laje(curto).is_err());
        let fina = DadosDeLaje {
            espessura: 0.0,
            ..laje(nivel, quadrado(6000.0))
        };
        assert!(sessao.criar_laje(fina).is_err());
        let sem_nome = DadosDeLaje {
            nome: "   ".into(),
            ..laje(nivel, quadrado(6000.0))
        };
        assert!(sessao.criar_laje(sem_nome).unwrap_err().contains("nome"));
        let mut outro = Projeto::novo("Outra");
        let nivel_de_fora = outro
            .transacao("n", |tx| {
                Ok(tx.inserir(Nivel {
                    nome: "X".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap()
            .0;
        assert!(
            sessao
                .criar_laje(laje(nivel_de_fora, quadrado(6000.0)))
                .is_err()
        );
        assert!(sessao.projeto().lajes().is_empty());
    }

    /// R6 (revisão do PR 130): a faixa de 80 a 400 mm vale na criação e na edição, pelo caminho do
    /// app (`Sessao`), e não só na transação do modelo.
    #[test]
    fn r6_laje_recusa_espessura_fora_de_80_a_400_na_criacao_e_na_edicao() {
        let (mut sessao, nivel, _, _) = sessao_com_sala();
        let com = |espessura: f64| DadosDeLaje {
            espessura,
            ..laje(nivel, quadrado(6000.0))
        };
        let fina = sessao.criar_laje(com(5.0));
        assert!(fina.is_err(), "criar 5 mm aceitou");
        assert!(
            sessao.criar_laje(com(3000.0)).is_err(),
            "criar 3000 mm aceitou"
        );
        assert!(sessao.projeto().lajes().is_empty());
        let id = sessao.criar_laje(com(80.0)).expect("80 mm é válida");
        let erro = sessao.editar_laje(id, com(5.0)).unwrap_err();
        assert!(erro.contains("80") && erro.contains("400"), "{erro}");
        assert_eq!(sessao.projeto().lajes().obter(id).unwrap().espessura, 80.0);
        sessao.editar_laje(id, com(400.0)).expect("400 mm é válida");
    }

    /// R6: um arquivo com laje fora da faixa abre (sem recusa) e o aviso sai ao abrir. A laje antiga
    /// continua editável sem mudar a espessura; mudá-la exige a faixa.
    #[test]
    fn r6_arquivo_com_laje_fora_da_faixa_abre_com_aviso_e_nao_e_recusado() {
        use std::collections::BTreeMap;
        let mut projeto = Projeto::novo("Antiga");
        let ((nivel, id), _) = projeto
            .transacao("laje antiga", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let id = tx.inserir(Laje {
                    nome: "Antiga".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    contorno: quadrado(4000.0),
                    aberturas: Vec::new(),
                    elevacao_topo: 0.0,
                    espessura: 5.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok((nivel, id))
            })
            .unwrap();
        let (mut sessao, avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());
        assert!(
            sessao.projeto().lajes().contem(id),
            "a laje antiga some ao abrir"
        );
        assert!(
            avisos
                .iter()
                .any(|a| matches!(a, AvisoAoAbrir::LajeForaDaFaixa { .. })),
            "o aviso de laje fora da faixa não saiu: {avisos:?}"
        );
        let mantem = DadosDeLaje {
            nome: "Antiga".into(),
            ..laje(nivel, quadrado(4000.0))
        };
        assert!(
            sessao.editar_laje(id, mantem).is_ok(),
            "editar sem mudar a espessura devia aceitar"
        );
        let muda = DadosDeLaje {
            espessura: 6.0,
            ..laje(nivel, quadrado(4000.0))
        };
        assert!(sessao.editar_laje(id, muda).is_err());
    }

    /// S1: arquivo antigo com cobertura em L de 6 águas abre com aviso (sem recusa). A transação da
    /// sessão que muda o contorno dela é recusada com a mensagem de "divida em coberturas convexas".
    #[test]
    fn s1_cobertura_em_l_com_varias_aguas_abre_com_aviso_e_nao_muda_por_transacao() {
        use std::collections::BTreeMap;
        let mut projeto = Projeto::novo("S1 editor");
        let (nivel, _) = projeto
            .transacao("nível", |tx| {
                Ok(tx.inserir(modelo::Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        let (id, _) = projeto
            .transacao("cobertura convexa", |tx| {
                Ok(tx.inserir(modelo::Cobertura {
                    nivel,
                    contorno: quadrado(4000.0),
                    aguas: (0..4)
                        .map(|i| modelo::Agua {
                            aresta_baixa: (i, (i + 1) % 4),
                            caimento: Some(30.0),
                        })
                        .collect(),
                    beiral: 0.0,
                    platibanda: None,
                    material: None,
                    acabamento: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        let em_l = [
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_000.0),
            (4_000.0, 4_000.0),
            (4_000.0, 10_000.0),
            (0.0, 10_000.0),
        ];
        let mut json = serde_json::to_value(&projeto).unwrap();
        let entrada = json["coberturas"][id.uuid().to_string()]
            .as_object_mut()
            .unwrap();
        entrada.insert(
            "contorno".into(),
            serde_json::to_value(em_l.iter().map(|&(x, y)| pt(x, y)).collect::<Vec<_>>()).unwrap(),
        );
        entrada.insert(
            "aguas".into(),
            serde_json::to_value(
                (0..6)
                    .map(|i| modelo::Agua {
                        aresta_baixa: (i, (i + 1) % 6),
                        caimento: Some(30.0),
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap(),
        );
        let projeto: Projeto = serde_json::from_value(json).expect("arquivo antigo abre");
        let (mut sessao, avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());
        assert!(
            avisos.iter().any(|a| matches!(
                a,
                AvisoAoAbrir::CoberturaNaoConvexaComVariasAguas { nomes } if nomes == &["Cobertura 1".to_string()]
            )),
            "o aviso da cobertura em L não saiu: {avisos:?}"
        );
        // Outro L de 6 águas (metade do tamanho): muda o contorno, então a transação recusa.
        let em_l_menor: Vec<PontoPlanta> =
            em_l.iter().map(|&(x, y)| pt(x / 2.0, y / 2.0)).collect();
        let resultado = sessao.executar_transacao_peso("mudar contorno", |tx| {
            tx.alterar(id, |c| c.contorno = em_l_menor)
        });
        let Err(erro) = resultado else {
            panic!("a transação devia ser recusada");
        };
        assert!(
            erro.to_string().contains("divida em coberturas convexas"),
            "{erro}"
        );
    }

    /// S6: arquivo antigo com a cobertura em L de uma água na aresta que corta abre com o aviso da beira
    /// cortando o contorno (sem recusa). Mudar só o beiral dela passa pela sessão.
    #[test]
    fn s6_cobertura_com_beira_cortando_abre_com_aviso_e_beiral_passa() {
        use std::collections::BTreeMap;
        let mut projeto = Projeto::novo("S6 editor");
        let (nivel, _) = projeto
            .transacao("nível", |tx| {
                Ok(tx.inserir(modelo::Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        let (id, _) = projeto
            .transacao("cobertura convexa", |tx| {
                Ok(tx.inserir(modelo::Cobertura {
                    nivel,
                    contorno: quadrado(4000.0),
                    aguas: vec![modelo::Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    }],
                    beiral: 0.0,
                    platibanda: None,
                    material: None,
                    acabamento: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        let em_l = [
            (0.0, 0.0),
            (10_000.0, 0.0),
            (10_000.0, 4_000.0),
            (4_000.0, 4_000.0),
            (4_000.0, 10_000.0),
            (0.0, 10_000.0),
        ];
        let mut json = serde_json::to_value(&projeto).unwrap();
        let entrada = json["coberturas"][id.uuid().to_string()]
            .as_object_mut()
            .unwrap();
        entrada.insert(
            "contorno".into(),
            serde_json::to_value(em_l.iter().map(|&(x, y)| pt(x, y)).collect::<Vec<_>>()).unwrap(),
        );
        entrada.insert(
            "aguas".into(),
            serde_json::to_value(vec![modelo::Agua {
                aresta_baixa: (2, 3),
                caimento: Some(30.0),
            }])
            .unwrap(),
        );
        let projeto: Projeto = serde_json::from_value(json).expect("arquivo antigo abre");
        let (mut sessao, avisos) = Sessao::de_arquivo(projeto, &BTreeMap::new());
        assert!(
            avisos.iter().any(|a| matches!(
                a,
                AvisoAoAbrir::CoberturaComBeiraCortandoOContorno { nomes } if nomes == &["Cobertura 1".to_string()]
            )),
            "o aviso da beira cortando o contorno não saiu: {avisos:?}"
        );
        assert!(
            !avisos
                .iter()
                .any(|a| matches!(a, AvisoAoAbrir::CoberturaNaoConvexaComVariasAguas { .. })),
            "uma água só não é S1: {avisos:?}"
        );
        let resultado =
            sessao.executar_transacao_peso("beiral", |tx| tx.alterar(id, |c| c.beiral = 300.0));
        assert!(resultado.is_ok(), "trocar só o beiral não é recusado");
    }

    #[test]
    fn criar_pilar_retangular_e_circular_e_recusar_medidas_zero() {
        let (mut sessao, nivel, _, _) = sessao_com_sala();
        sessao.criar_pilar(pilar(nivel)).unwrap();
        let circular = DadosDePilar {
            perfil: PerfilPilar::Circular {
                centro: pt(3000.0, 1500.0),
                raio: 100.0,
            },
            ..pilar(nivel)
        };
        let id = sessao.criar_pilar(circular).unwrap();
        assert_eq!(sessao.projeto().pilares().len(), 2);
        sessao.remover_pilar(id).unwrap();
        let sem_altura = DadosDePilar {
            altura: 0.0,
            ..pilar(nivel)
        };
        assert!(sessao.criar_pilar(sem_altura).is_err());
        let sem_largura = DadosDePilar {
            perfil: PerfilPilar::Retangular {
                centro: pt(0.0, 0.0),
                largura: 0.0,
                profundidade: 300.0,
                angulo_graus: 0.0,
            },
            ..pilar(nivel)
        };
        assert!(sessao.criar_pilar(sem_largura).is_err());
        assert_eq!(sessao.projeto().pilares().len(), 1);
    }

    #[test]
    fn viga_editar_e_recusar_comprimento_zero() {
        let (mut sessao, nivel, _, _) = sessao_com_sala();
        let id = sessao.criar_viga(viga(nivel)).unwrap();
        let mut nova = viga(nivel);
        nova.fim = pt(4000.0, 500.0);
        sessao.editar_viga(id, nova).unwrap();
        assert_eq!(sessao.projeto().vigas().obter(id).unwrap().fim.x, 4000.0);
        let parada = DadosDeViga {
            fim: pt(0.0, 500.0),
            ..viga(nivel)
        };
        assert!(
            sessao
                .criar_viga(parada)
                .unwrap_err()
                .contains("comprimento")
        );
        sessao.remover_viga(id).unwrap();
        assert!(sessao.projeto().vigas().is_empty());
    }

    #[test]
    fn ponto_no_piso_do_comodo_e_na_parede_e_altura_a_definir() {
        let (mut sessao, _, comodo, parede) = sessao_com_sala();
        let no_piso = DadosDePonto {
            tipo: TipoDePonto::TomadaMedia,
            apoio: ApoioDoPonto::Piso {
                comodo,
                ponto: pt(500.0, 500.0),
            },
            altura: None,
            circuito: Some("C1".into()),
            observacao: String::new(),
        };
        let id = sessao.criar_ponto(no_piso.clone()).unwrap();
        assert_eq!(sessao.projeto().pontos().obter(id).unwrap().altura, None);
        let na_parede = DadosDePonto {
            tipo: TipoDePonto::Interruptor,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao: 800.0,
                lado_referencia: true,
            },
            altura: Some(1100.0),
            circuito: None,
            observacao: "Ao lado da porta".into(),
        };
        sessao.criar_ponto(na_parede).unwrap();
        assert_eq!(sessao.projeto().pontos().len(), 2);
        sessao.remover_ponto(id).unwrap();
        assert_eq!(sessao.projeto().pontos().len(), 1);
    }

    #[test]
    fn ponto_fora_do_comodo_e_recusado_pelo_modelo_e_desfeito() {
        let (mut sessao, _, comodo, _) = sessao_com_sala();
        let fora = DadosDePonto {
            tipo: TipoDePonto::LuzDeTeto,
            apoio: ApoioDoPonto::Piso {
                comodo,
                ponto: pt(9000.0, 9000.0),
            },
            altura: None,
            circuito: None,
            observacao: String::new(),
        };
        assert!(sessao.criar_ponto(fora).is_err());
        assert!(sessao.projeto().pontos().is_empty());
    }

    #[test]
    fn remover_pelo_painel_tira_a_laje_da_selecao() {
        let (mut sessao, nivel, _, _) = sessao_com_sala();
        let id = sessao.criar_laje(laje(nivel, quadrado(6000.0))).unwrap();
        sessao.selecao.selecionar_so(Item::Laje(id));
        assert!(sessao.selecao.contem(Item::Laje(id)));
        sessao.remover_laje(id).unwrap();
        assert!(sessao.selecao.is_empty());
    }

    /// Uma sala de 6 x 3 m com um ponto criado, altura 1100 mm, sem circuito: na parede (posição
    /// 800, interruptor ou tomada) ou no piso (1000, 1000).
    fn sala_com_ponto(tipo: TipoDePonto, na_parede: bool) -> (Sessao, Id<Ponto>) {
        let (mut sessao, _, comodo, parede) = sessao_com_sala();
        let apoio = if na_parede {
            ApoioDoPonto::Parede {
                parede,
                posicao: 800.0,
                lado_referencia: true,
            }
        } else {
            ApoioDoPonto::Piso {
                comodo,
                ponto: pt(1000.0, 1000.0),
            }
        };
        let id = sessao
            .criar_ponto(DadosDePonto {
                tipo,
                apoio,
                altura: Some(1100.0),
                circuito: None,
                observacao: String::new(),
            })
            .unwrap();
        (sessao, id)
    }

    #[test]
    fn painel_sem_mudanca_nao_cria_passo_de_desfazer() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let valores = sessao.propriedades_do_ponto(id).unwrap();
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        // Sem passo novo, o único desfazer tira a criação do ponto.
        sessao.desfazer();
        assert!(!sessao.projeto().pontos().contem(id));
    }

    #[test]
    fn mudar_cada_campo_cria_um_passo_e_o_desfazer_devolve() {
        let mudancas: [fn(&mut PropriedadesDoPonto); 6] = [
            |v| v.tipo = TipoDePonto::InterruptorParalelo,
            |v| v.altura = Some(900.0),
            |v| v.altura = None,
            |v| v.lugar = LugarDoPonto::NaParede { posicao: 900.0 },
            |v| v.circuito = "C2".into(),
            |v| v.observacao = "Junto à porta".into(),
        ];
        for mudanca in mudancas {
            let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
            let antes = sessao.propriedades_do_ponto(id).unwrap();
            let mut valores = antes.clone();
            mudanca(&mut valores);
            sessao
                .aplicar_propriedades_do_ponto(id, valores.clone())
                .unwrap();
            assert_eq!(sessao.propriedades_do_ponto(id).unwrap(), valores);
            sessao.desfazer();
            assert_eq!(sessao.propriedades_do_ponto(id).unwrap(), antes);
            assert!(
                sessao.projeto().pontos().contem(id),
                "um passo só: a criação continua"
            );
        }
    }

    #[test]
    fn tomada_na_parede_vira_interruptor_e_tomada_no_piso_nao() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::TomadaBaixa, true);
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.tipo = TipoDePonto::Interruptor;
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        assert_eq!(
            sessao.projeto().pontos().obter(id).unwrap().tipo,
            TipoDePonto::Interruptor
        );

        let (mut sessao, id) = sala_com_ponto(TipoDePonto::TomadaBaixa, false);
        let antes = sessao.propriedades_do_ponto(id).unwrap();
        let mut valores = antes.clone();
        valores.tipo = TipoDePonto::Interruptor;
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores)
                .unwrap_err(),
            "Interruptor não fica no piso: apague e marque de novo."
        );
        assert_eq!(sessao.propriedades_do_ponto(id).unwrap(), antes);
    }

    #[test]
    fn interruptor_antigo_no_piso_aceita_mudar_a_altura() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, false);
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.altura = Some(1200.0);
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        assert_eq!(
            sessao.projeto().pontos().obter(id).unwrap().altura,
            Some(1200.0)
        );
    }

    #[test]
    fn lugar_de_outra_especie_e_recusado() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.lugar = LugarDoPonto::NoPiso {
            x: 1000.0,
            y: 1000.0,
        };
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores)
                .unwrap_err(),
            "O ponto não muda de apoio pelo painel: apague e marque de novo."
        );
    }

    #[test]
    fn posicao_na_parede_e_xy_no_piso_fora_do_lugar_sao_recusados() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let antes = sessao.propriedades_do_ponto(id).unwrap();
        let mut valores = antes.clone();
        valores.lugar = LugarDoPonto::NaParede { posicao: 100_000.0 };
        assert!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores.clone())
                .unwrap_err()
                .contains("fora da parede")
        );
        valores.lugar = LugarDoPonto::NaParede { posicao: -1.0 };
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores)
                .unwrap_err(),
            "A posição do ponto na parede precisa ser zero ou maior."
        );

        let (mut sessao, id) = sala_com_ponto(TipoDePonto::TomadaBaixa, false);
        let antes_piso = sessao.propriedades_do_ponto(id).unwrap();
        let mut valores = antes_piso.clone();
        valores.lugar = LugarDoPonto::NoPiso {
            x: 9000.0,
            y: 1000.0,
        };
        assert!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores)
                .unwrap_err()
                .contains("está fora do cômodo")
        );
        assert_eq!(sessao.propriedades_do_ponto(id).unwrap(), antes_piso);
        assert_eq!(antes.tipo, TipoDePonto::Interruptor);
    }

    #[test]
    fn circuito_e_observacao_aceitam_64_e_500_e_recusam_o_passo_seguinte() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.circuito = "ç".repeat(65);
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores.clone())
                .unwrap_err(),
            "O circuito pode ter no máximo 64 caracteres."
        );
        valores.circuito = "ç".repeat(64);
        sessao
            .aplicar_propriedades_do_ponto(id, valores.clone())
            .unwrap();
        assert_eq!(
            sessao.projeto().pontos().obter(id).unwrap().circuito,
            Some("ç".repeat(64))
        );
        valores.observacao = "é".repeat(501);
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores.clone())
                .unwrap_err(),
            "A observação pode ter no máximo 500 caracteres."
        );
        valores.observacao = "é".repeat(500);
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        assert_eq!(
            sessao.projeto().pontos().obter(id).unwrap().observacao,
            "é".repeat(500)
        );
    }

    #[test]
    fn circuito_so_com_espacos_vira_none() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.circuito = "C1".into();
        sessao
            .aplicar_propriedades_do_ponto(id, valores.clone())
            .unwrap();
        valores.circuito = "  ".into();
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        assert_eq!(sessao.projeto().pontos().obter(id).unwrap().circuito, None);
    }

    #[test]
    fn altura_acima_do_topo_e_recusada_e_none_vale() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.altura = Some(2701.0);
        assert!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores.clone())
                .unwrap_err()
                .contains("passa do topo")
        );
        valores.altura = None;
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        assert_eq!(sessao.projeto().pontos().obter(id).unwrap().altura, None);
    }

    #[test]
    fn somente_leitura_e_ponto_apagado_sao_recusados() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let valores = sessao.propriedades_do_ponto(id).unwrap();
        sessao.definir_somente_leitura(true);
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores.clone())
                .unwrap_err(),
            "O projeto está aberto somente para leitura."
        );
        sessao.definir_somente_leitura(false);
        sessao.remover_ponto(id).unwrap();
        assert_eq!(
            sessao
                .aplicar_propriedades_do_ponto(id, valores)
                .unwrap_err(),
            "Esse ponto não existe mais."
        );
        assert!(sessao.propriedades_do_ponto(id).is_none());
    }

    #[test]
    fn fase_construir_e_etiquetas_do_ponto_ficam() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        let etiqueta = sessao
            .aplicar_no_projeto(|projeto| {
                projeto.transacao("Etiqueta do ponto", |tx| {
                    let etiqueta = tx.inserir(modelo::Etiqueta {
                        nome: "Elétrica".into(),
                        cor: [0, 0, 0],
                        visivel: true,
                    });
                    tx.alterar(id, |p| {
                        p.fase = Fase::Construir;
                        p.etiquetas = vec![etiqueta];
                    })?;
                    Ok(etiqueta)
                })
            })
            .unwrap();
        let mut valores = sessao.propriedades_do_ponto(id).unwrap();
        valores.altura = Some(900.0);
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        let p = sessao.projeto().pontos().obter(id).unwrap();
        assert_eq!(p.altura, Some(900.0));
        assert_eq!(p.fase, Fase::Construir);
        assert_eq!(p.etiquetas, vec![etiqueta]);
    }

    #[test]
    fn texto_igual_ao_gravado_nao_e_aparado_e_nao_cria_passo() {
        let (mut sessao, id) = sala_com_ponto(TipoDePonto::Interruptor, true);
        // Texto com espaço nas pontas, como um projeto antigo traria.
        sessao
            .aplicar_no_projeto(|projeto| {
                projeto.transacao("Texto antigo", |tx| {
                    tx.alterar(id, |p| {
                        p.circuito = Some("C1 ".into());
                        p.observacao = "Geladeira ".into();
                    })
                })
            })
            .unwrap();
        let valores = sessao.propriedades_do_ponto(id).unwrap();
        assert_eq!(valores.circuito, "C1 ");
        assert_eq!(valores.observacao, "Geladeira ");
        sessao.aplicar_propriedades_do_ponto(id, valores).unwrap();
        let p = sessao.projeto().pontos().obter(id).unwrap();
        assert_eq!(p.circuito.as_deref(), Some("C1 "));
        assert_eq!(p.observacao, "Geladeira ");
        // Sem passo novo, o desfazer tira o "Texto antigo" e o circuito volta a não existir.
        sessao.desfazer();
        assert_eq!(sessao.projeto().pontos().obter(id).unwrap().circuito, None);
    }

    fn dados_do_ponto(parede: Id<Parede>, altura: Option<f64>) -> DadosDePonto {
        DadosDePonto {
            tipo: TipoDePonto::AguaFria,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao: 1000.0,
                lado_referencia: true,
            },
            altura,
            circuito: None,
            observacao: String::new(),
        }
    }

    #[test]
    fn editar_ponto_mudando_a_altura_mantem_o_cano() {
        let (mut sessao, _nivel, _comodo, parede) = sessao_com_sala();
        let id = sessao
            .criar_ponto(dados_do_ponto(parede, Some(900.0)))
            .expect("o ponto cabe na parede");
        let cano = vec![
            CaminhoDoCano {
                trechos: vec![
                    TrechoDoCano {
                        sentido: SentidoDoCano::Cima,
                        comprimento: Some(500.0),
                    },
                    TrechoDoCano {
                        sentido: SentidoDoCano::Inicio,
                        comprimento: Some(800.0),
                    },
                    TrechoDoCano {
                        sentido: SentidoDoCano::Cima,
                        comprimento: None,
                    },
                ],
            },
            CaminhoDoCano {
                trechos: vec![TrechoDoCano {
                    sentido: SentidoDoCano::Baixo,
                    comprimento: None,
                }],
            },
        ];
        sessao
            .aplicar_no_projeto(|projeto| {
                projeto.transacao("cano do ponto", |tx| {
                    tx.alterar(id, |q| q.cano = cano.clone())
                })
            })
            .expect("o cano grava");

        sessao
            .editar_ponto(id, dados_do_ponto(parede, Some(1200.0)))
            .expect("a altura muda");
        let ponto = sessao.projeto().pontos().obter(id).expect("o ponto existe");
        assert_eq!(ponto.altura, Some(1200.0));
        assert_eq!(ponto.cano, cano, "editar a altura não mexe no cano");
    }

    #[test]
    fn painel_mudando_a_altura_mantem_o_cano() {
        let (mut sessao, _nivel, _comodo, parede) = sessao_com_sala();
        let id = sessao
            .criar_ponto(dados_do_ponto(parede, Some(900.0)))
            .expect("o ponto cabe na parede");
        let cano = vec![CaminhoDoCano {
            trechos: vec![TrechoDoCano {
                sentido: SentidoDoCano::Cima,
                comprimento: None,
            }],
        }];
        sessao
            .aplicar_no_projeto(|projeto| {
                projeto.transacao("cano do ponto", |tx| {
                    tx.alterar(id, |q| q.cano = cano.clone())
                })
            })
            .expect("o cano grava");

        let mut valores = sessao.propriedades_do_ponto(id).expect("o ponto existe");
        valores.altura = Some(1300.0);
        sessao
            .aplicar_propriedades_do_ponto(id, valores)
            .expect("o painel muda a altura");
        let ponto = sessao.projeto().pontos().obter(id).expect("o ponto existe");
        assert_eq!(ponto.altura, Some(1300.0));
        assert_eq!(ponto.cano, cano, "o painel não mexe no cano");
    }
}
