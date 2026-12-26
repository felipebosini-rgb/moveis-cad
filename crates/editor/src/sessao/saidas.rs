//! As saídas do Modo Arquitetura (B4): o caderno de pranchas gerado do modelo, a exportação de
//! quantitativos e a exportação de IFC4. O caderno muda o projeto, em um passo só (com desfazer e
//! com o registro na fila de gravação). As duas exportações só leem o projeto e gravam uma pasta
//! nova no destino escolhido.
//!
//! Os perfis vêm de fábrica (`perfis_de_fabrica()` de cada pacote): o primeiro de cada lista é o
//! padrão da tela. A tela troca o autor e o escritório no IFC sobre uma cópia do perfil.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cad2d::caderno::{
    self, DadosDoCarimboDoCaderno, MovelNoCaderno, OpcoesDoCaderno, OpcoesDoCadernoDosMoveis,
    Pendencia, PlanoDoCadernoDosMoveis, ResultadoAplicacao, SelecaoDeMoveis, TipoDeCaderno,
};
use ifc::PerfilIfc;
use modelo::{Ambiente, Id, Movel, Prancha, Projeto};
use quantitativos::PerfilQuantitativos;

use super::Sessao;

/// Quantos avisos do caderno dos móveis a mensagem da sessão mostra (a mensagem é uma linha da tela).
const AVISOS_NA_MENSAGEM: usize = 5;

/// Os perfis de fábrica de quantitativos. O primeiro é o padrão.
pub fn perfis_de_quantitativos() -> Vec<PerfilQuantitativos> {
    quantitativos::perfil::perfis_de_fabrica()
}

/// Os perfis de fábrica de IFC. O primeiro é o padrão.
pub fn perfis_de_ifc() -> Vec<PerfilIfc> {
    ifc::perfis_de_fabrica()
}

/// O nome da obra para a pasta de saída: o nome do projeto, ou "obra" se estiver em branco.
fn nome_da_obra(sessao: &Sessao) -> String {
    let nome = sessao.projeto().meta().nome.trim();
    if nome.is_empty() {
        "obra".to_owned()
    } else {
        nome.to_owned()
    }
}

/// Uma linha da prévia do caderno: uma prancha que a geração criaria (PR 9b, item 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDaPrevia {
    pub nome: String,
    /// O formato da folha, como `A3 paisagem`.
    pub folha: String,
    /// A escala das vistas da prancha: `1:50`, ou `Indicadas` se há mais de uma.
    pub escala: String,
    /// Quantas vistas a prancha mostra.
    pub vistas: usize,
    /// Quantas pendências aparecem nela (o selo CONFERIR).
    pub pendencias: usize,
    /// Se uma vista de escala fixa não cabe na folha (a pendência bloqueia o PDF final).
    pub nao_cabe: bool,
}

/// A prévia do caderno: as pranchas que a geração criaria, com os avisos e a quantidade de
/// pendências. Sai de uma cópia do projeto: a prévia não muda o projeto.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PreviaDoCaderno {
    pub pranchas: Vec<LinhaDaPrevia>,
    /// Avisos da geração que não são pendência (escala que desceu, cliente vazio...).
    pub avisos: Vec<String>,
    /// Pendências no total (as que bloqueiam o PDF final, entre elas a vista que não cabe).
    pub pendencias: usize,
}

/// A prévia do caderno dos móveis: as pranchas que a geração criaria, com os avisos, as pendências, os
/// móveis do caderno e quantas pranchas saem ou ficam. Sai de uma cópia do projeto: não muda nada.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviaDoCadernoDosMoveis {
    pub pranchas: Vec<LinhaDaPrevia>,
    /// O que cada prancha mostra, uma entrada por prancha (na mesma ordem): "índice", ou as vistas pelo nome
    /// sem o rótulo do móvel, juntas (`interna, corte e peças`; `peças 2` nas páginas seguintes).
    pub conteudos: Vec<String>,
    /// Os avisos da geração (os de carga, os do carimbo, os de escala e os de cada móvel).
    pub avisos: Vec<String>,
    /// As pendências do caderno dos móveis (as que bloqueiam o PDF final).
    pub pendencias: Vec<Pendencia>,
    /// Os móveis do caderno, na ordem dele.
    pub moveis: Vec<MovelNoCaderno>,
    /// Quantos avisos ficaram de fora de `avisos` (o teto do plano é de 200): a conta é de verdade.
    pub avisos_omitidos: usize,
    /// Pranchas do caderno dos móveis que existem hoje e a geração tira (não editadas, fora do plano).
    pub saem: usize,
    /// Pranchas do caderno dos móveis que a pessoa editou à mão e que a geração preserva.
    pub editadas_que_ficam: usize,
    /// Das editadas que ficam, quantas mudam de nome (a da prancha ou o de alguma vista) porque o móvel ganhou
    /// outro rótulo (M5b, correções 4, item 5).
    pub retituladas: usize,
}

/// As pranchas do caderno dos móveis que estão no projeto (só as do caderno dos móveis: nem as da
/// arquitetura nem as feitas à mão).
fn pranchas_do_caderno_dos_moveis(projeto: &Projeto) -> Vec<Id<Prancha>> {
    projeto
        .pranchas()
        .iter()
        .filter(|(_, p)| caderno::caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Marcenaria))
        .map(|(id, _)| id)
        .collect()
}

/// Quantas pranchas do caderno dos móveis saem e quantas editadas ficam. `antes` são as do caderno
/// dos móveis antes da geração; `depois` é o projeto depois dela e `criadas` as pranchas que ela criou.
/// Sai: presente antes e ausente depois, pelo `Id`. Fica editada: presente antes e depois, e fora de
/// `criadas` (a geração a preservou).
fn saidas_do_caderno_dos_moveis(
    antes: &[Id<Prancha>],
    depois: &Projeto,
    criadas: &[Id<Prancha>],
) -> (usize, usize) {
    let depois_do_caderno = pranchas_do_caderno_dos_moveis(depois);
    let saem = antes
        .iter()
        .filter(|id| !depois_do_caderno.contains(id))
        .count();
    let editadas_que_ficam = antes
        .iter()
        .filter(|id| depois_do_caderno.contains(id) && !criadas.contains(id))
        .count();
    (saem, editadas_que_ficam)
}

/// Quantas das pranchas editadas que a geração preserva mudam de nome (a da prancha ou o de alguma vista) na cópia com o
/// caderno aplicado (M5b, correções 4, item 5). `titulos_antes` são os títulos das pranchas do caderno dos móveis
/// antes da aplicação (M6a: guardados antes, porque a cópia muda); uma prancha fora dele não entra.
fn retituladas_do_caderno_dos_moveis(
    titulos_antes: &BTreeMap<Id<Prancha>, (Option<String>, Vec<String>)>,
    depois: &Projeto,
    preservadas: &[Id<Prancha>],
) -> usize {
    preservadas
        .iter()
        .filter(|id| {
            titulos_antes
                .get(*id)
                .is_some_and(|antes| *antes != titulos_da_prancha(depois, **id))
        })
        .count()
}

/// O nome da prancha e os das vistas que ela mostra, na ordem das janelas.
fn titulos_da_prancha(projeto: &Projeto, id: Id<Prancha>) -> (Option<String>, Vec<String>) {
    let nome = projeto.obter(id).map(|p| p.nome.clone());
    let vistas = projeto
        .vista()
        .desenho_da_prancha(id)
        .map(|(_, d)| {
            d.documento
                .folhas
                .iter()
                .flat_map(|f| f.entidades.iter())
                .filter_map(|e| match &e.forma {
                    modelo::Forma2D::Janela(j) => j
                        .vista
                        .and_then(|v| projeto.obter(v))
                        .map(|def| def.nome.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    (nome, vistas)
}

/// Erro quando nenhum móvel entra no caderno: seleção vazia, móvel que não existe ou projeto sem móvel.
fn exigir_moveis(plano: &PlanoDoCadernoDosMoveis) -> Result<(), String> {
    if plano.moveis.is_empty() {
        Err("Marque pelo menos um móvel.".to_owned())
    } else {
        Ok(())
    }
}

/// A linha da prévia da prancha `id` da cópia com o caderno aplicado. A folha, a escala e o "não
/// cabe" saem da própria prancha, como o carimbo os mostra; as vistas e as pendências vêm do plano.
/// `chave_nao_cabe` é a chave de "não cabe" do caderno da prancha.
fn linha_da_previa(
    projeto: &Projeto,
    id: Id<Prancha>,
    vistas: usize,
    pendencias: usize,
    chave_nao_cabe: &str,
) -> Option<LinhaDaPrevia> {
    let prancha = projeto.obter(id)?;
    // A escala que o carimbo mostra (a de depois do enquadramento). A data não entra aqui.
    let escala = modelo::valores_automaticos(projeto.vista(), id, "")
        .and_then(|campos| {
            campos
                .into_iter()
                .find(|(c, _)| *c == modelo::CampoAutomatico::EscalaDasVistas)
                .map(|(_, v)| v)
        })
        .unwrap_or_default();
    Some(LinhaDaPrevia {
        nome: prancha.nome.clone(),
        folha: prancha.formato.rotulo(),
        escala,
        vistas,
        pendencias,
        nao_cabe: prancha.carimbo.campos.contains_key(chave_nao_cabe),
    })
}

/// A mensagem da sessão depois de gerar o caderno dos móveis: as pranchas, as preservadas e até
/// [`AVISOS_NA_MENSAGEM`] avisos (a mensagem é uma linha da tela). `omitidos` são os avisos que o plano
/// já deixou de fora da lista (ver `PlanoDoCadernoDosMoveis::avisos_omitidos`): o total conta com eles.
fn mensagem_do_caderno_dos_moveis(
    criadas: usize,
    preservadas: usize,
    avisos: &[String],
    omitidos: usize,
) -> String {
    let mut mensagem =
        format!("Caderno dos móveis gerado: {criadas} prancha(s), {preservadas} preservada(s).");
    for aviso in avisos.iter().take(AVISOS_NA_MENSAGEM) {
        mensagem.push_str(&format!(" Aviso: {aviso}"));
    }
    let total = avisos.len() + omitidos;
    if total > AVISOS_NA_MENSAGEM {
        let resto = total - AVISOS_NA_MENSAGEM;
        let palavra = if resto == 1 { "aviso" } else { "avisos" };
        mensagem.push_str(&format!(" E mais {resto} {palavra}."));
    }
    mensagem
}

impl Sessao {
    /// Os dados do carimbo que o caderno põe em cada prancha: o escritório (da configuração do
    /// usuário) e o carimbo da empresa, se há.
    fn dados_do_carimbo_do_caderno(&self) -> DadosDoCarimboDoCaderno {
        let escritorio = self.configuracao().dados_do_escritorio().clone();
        DadosDoCarimboDoCaderno {
            escritorio: escritorio.nome,
            arquiteto: escritorio.arquiteto,
            registro: escritorio.registro,
            telefone: escritorio.telefone,
            email: escritorio.email,
            site: escritorio.site,
            carimbo_da_empresa: self
                .prancha()
                .carimbo_da_empresa()
                .map(|c| c.pacote().clone()),
        }
    }

    /// A prévia do caderno com estas opções: as pranchas que a geração criaria, com nome, folha,
    /// escala, vistas e pendências. Aplica o plano numa **cópia** do projeto, então a escala e a
    /// folha são as que saem de fato (inclusive o enquadramento), e o projeto não muda.
    pub fn previa_do_caderno(&self, opcoes: &OpcoesDoCaderno) -> Result<PreviaDoCaderno, String> {
        let dados = self.dados_do_carimbo_do_caderno();
        let mut copia = self.projeto().clone();
        let plano = caderno::gerar_com_dados(&copia, opcoes, &dados);
        let resultado = caderno::aplicar(&mut copia, &plano)?;
        let mut pranchas = Vec::with_capacity(resultado.pranchas_criadas.len());
        for (k, id) in resultado.pranchas_criadas.iter().enumerate() {
            let Some(nome) = copia.obter(*id).map(|p| p.nome.as_str()) else {
                continue;
            };
            let pendencias = plano
                .pendencias
                .iter()
                .filter(|p| p.prancha.split(", ").any(|n| n == nome))
                .count();
            let vistas = plano
                .pranchas
                .get(k)
                .map_or(0, |pp| pp.vistas_indices.len());
            pranchas.extend(linha_da_previa(
                &copia,
                *id,
                vistas,
                pendencias,
                caderno::CAMPO_NAO_CABE,
            ));
        }
        Ok(PreviaDoCaderno {
            pranchas,
            avisos: resultado.avisos,
            pendencias: plano.pendencias.len(),
        })
    }
}

/// Uma linha dos móveis do caderno, como a tela a lista (M6a): o `Id`, o número do texto do caderno ("A-01" ou
/// "A DEFINIR"), o nome, o ambiente (`None` se o ambiente não existe mais) e se o móvel não tem peça.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovelParaOCaderno {
    pub movel: Id<Movel>,
    pub numero: String,
    pub nome: String,
    pub ambiente: Option<Id<Ambiente>>,
    pub nome_do_ambiente: String,
    pub sem_pecas: bool,
}

/// A mensagem quando o projeto mudou entre a prévia e a aplicação (M6a): a aplicação não muda nada.
const ERRO_PROJETO_MUDOU: &str =
    "O projeto mudou depois da prévia: espere a prévia nova e aplique de novo.";

/// O que a prévia do caderno dos móveis precisa, tirado da sessão antes da conta (M6a): uma cópia do projeto, os
/// dados do carimbo, as opções, a seleção e a versão do projeto. Não faz conta nenhuma: quem a faz é
/// [`TrabalhoDoCadernoDosMoveis::executar`], que pode rodar numa thread sem parar a tela. É `Send + 'static`.
pub struct TrabalhoDoCadernoDosMoveis {
    projeto: Projeto,
    dados: DadosDoCarimboDoCaderno,
    opcoes: OpcoesDoCadernoDosMoveis,
    selecao: SelecaoDeMoveis,
    versao: u64,
    /// A sessão de origem ([`Sessao::identidade`]): um pronto de outro projeto não se aplica aqui.
    identidade: u64,
}

/// O resultado de [`TrabalhoDoCadernoDosMoveis::executar`]: a prévia para a tela, e o plano e a versão do projeto
/// guardados para [`Sessao::aplicar_caderno_dos_moveis_pronto`]. Não tem o projeto.
#[derive(Clone, Debug)]
pub struct CadernoDosMoveisPronto {
    pub previa: PreviaDoCadernoDosMoveis,
    plano: PlanoDoCadernoDosMoveis,
    versao: u64,
    identidade: u64,
}

/// O que a prancha `k` do plano mostra: "índice" (as primeiras pranchas, se há índice), ou as vistas dela pelo nome,
/// sem o rótulo do móvel (`A-01 Balcão: interna` vira `interna`), juntas como "a, b e c". As fichas de peça (D8,
/// M7b) saem num item só, no fim: "ficha da peça 3", "fichas das peças 3, 4 e 7" (ver [`texto_das_fichas`]).
fn conteudo_da_prancha(plano: &PlanoDoCadernoDosMoveis, k: usize) -> String {
    if k < plano.pranchas_de_indice {
        return "índice".to_owned();
    }
    let Some(prancha) = plano.plano.pranchas.get(k) else {
        return String::new();
    };
    let mut nomes: Vec<String> = Vec::new();
    let mut fichas: Vec<String> = Vec::new();
    for vista in prancha
        .vistas_indices
        .iter()
        .filter_map(|i| plano.plano.vistas.get(*i))
    {
        let nome = vista.definicao.nome.as_str();
        let rotulo = match &vista.definicao.tipo {
            modelo::TipoDaVista::DetalheDeMarcenaria { movel, .. } => plano.rotulos.get(movel),
            _ => None,
        };
        let sem_rotulo = rotulo
            .and_then(|r| nome.strip_prefix(format!("{r}: ").as_str()))
            .unwrap_or(nome);
        let eh_ficha = matches!(
            &vista.definicao.tipo,
            modelo::TipoDaVista::DetalheDeMarcenaria {
                conteudo: modelo::ConteudoDaMarcenaria::FichaDePeca { .. },
                ..
            }
        );
        match sem_rotulo.strip_prefix("ficha da peça ") {
            Some(numero) if eh_ficha => fichas.push(if numero.starts_with("sem número") {
                "sem número".to_owned()
            } else {
                numero.to_owned()
            }),
            _ => nomes.push(sem_rotulo.to_owned()),
        }
    }
    if !fichas.is_empty() {
        nomes.push(texto_das_fichas(&fichas));
    }
    juntar_e(&nomes)
}

/// O texto das fichas de uma prancha (D8, M7b): uma, "ficha da peça 3"; várias, "fichas das peças 3, 4 e 7"; mais
/// de 8, as 8 primeiras e "e mais N". `numeros` traz o número de cada peça, ou "sem número".
fn texto_das_fichas(numeros: &[String]) -> String {
    const MAX_NA_LISTA: usize = 8;
    if let [unico] = numeros {
        return format!("ficha da peça {unico}");
    }
    let corpo = if numeros.len() > MAX_NA_LISTA {
        format!(
            "{} e mais {}",
            numeros[..MAX_NA_LISTA].join(", "),
            numeros.len() - MAX_NA_LISTA
        )
    } else {
        juntar_e(numeros)
    };
    format!("fichas das peças {corpo}")
}

/// Os nomes juntos: "a", "a e b", "a, b e c".
fn juntar_e(nomes: &[String]) -> String {
    match nomes.split_last() {
        None => String::new(),
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
    }
}

impl TrabalhoDoCadernoDosMoveis {
    /// A conta da prévia com o projeto desta cópia: o plano, a aplicação na própria cópia e a prévia que sai dela.
    /// Não toca a sessão. Sem móvel no caderno, erro "Marque pelo menos um móvel.".
    pub fn executar(mut self) -> Result<CadernoDosMoveisPronto, String> {
        let plano = caderno::gerar_caderno_dos_moveis(
            &self.projeto,
            &self.opcoes,
            &self.selecao,
            &self.dados,
        );
        exigir_moveis(&plano)?;
        let antes = pranchas_do_caderno_dos_moveis(&self.projeto);
        // Os títulos de antes saem daqui: a aplicação abaixo muda esta cópia.
        let titulos_antes: BTreeMap<Id<Prancha>, (Option<String>, Vec<String>)> = antes
            .iter()
            .map(|id| (*id, titulos_da_prancha(&self.projeto, *id)))
            .collect();
        let (resultado, _) = caderno::aplicar_caderno_dos_moveis(&mut self.projeto, &plano)
            .map_err(|e| e.to_string())?;
        let copia = &self.projeto;
        let (saem, editadas_que_ficam) =
            saidas_do_caderno_dos_moveis(&antes, copia, &resultado.pranchas_criadas);
        let retituladas = retituladas_do_caderno_dos_moveis(
            &titulos_antes,
            copia,
            &resultado.pranchas_preservadas,
        );
        let mut pranchas = Vec::with_capacity(resultado.pranchas_criadas.len());
        let mut conteudos = Vec::with_capacity(resultado.pranchas_criadas.len());
        for (k, id) in resultado.pranchas_criadas.iter().enumerate() {
            let Some(nome) = copia.obter(*id).map(|p| p.nome.as_str()) else {
                continue;
            };
            // O nome pode ter vírgula: a pendência lista os nomes com ", ", então o casamento é por inteiro.
            let pendencias = plano
                .plano
                .pendencias
                .iter()
                .filter(|p| format!(", {}, ", p.prancha).contains(format!(", {nome}, ").as_str()))
                .count();
            let vistas = plano
                .plano
                .pranchas
                .get(k)
                .map_or(0, |pp| pp.vistas_indices.len());
            if let Some(linha) = linha_da_previa(
                copia,
                *id,
                vistas,
                pendencias,
                TipoDeCaderno::Marcenaria.campo_nao_cabe(),
            ) {
                pranchas.push(linha);
                conteudos.push(conteudo_da_prancha(&plano, k));
            }
        }
        let previa = PreviaDoCadernoDosMoveis {
            pranchas,
            conteudos,
            avisos: resultado.avisos,
            pendencias: plano.plano.pendencias.clone(),
            moveis: plano.moveis.clone(),
            avisos_omitidos: plano.avisos_omitidos,
            saem,
            editadas_que_ficam,
            retituladas,
        };
        Ok(CadernoDosMoveisPronto {
            previa,
            plano,
            versao: self.versao,
            identidade: self.identidade,
        })
    }
}

impl Sessao {
    /// Tira da sessão o que a prévia do caderno dos móveis precisa (M6a): a cópia do projeto, os dados do carimbo, as
    /// opções, a seleção e a versão. Não faz conta nenhuma: a conta é de [`TrabalhoDoCadernoDosMoveis::executar`].
    pub fn preparar_caderno_dos_moveis(
        &self,
        opcoes: &OpcoesDoCadernoDosMoveis,
        selecao: &SelecaoDeMoveis,
    ) -> TrabalhoDoCadernoDosMoveis {
        TrabalhoDoCadernoDosMoveis {
            projeto: self.projeto().clone(),
            dados: self.dados_do_carimbo_do_caderno(),
            opcoes: opcoes.clone(),
            selecao: selecao.clone(),
            versao: self.versao_do_projeto(),
            identidade: self.identidade(),
        }
    }

    /// A prévia do caderno dos móveis com estas opções e esta seleção: as pranchas que a geração
    /// criaria, com avisos, pendências, móveis, quantas saem e quantas editadas ficam. Aplica o plano
    /// numa **cópia** do projeto, então o projeto e o histórico não mudam.
    pub fn previa_do_caderno_dos_moveis(
        &self,
        opcoes: &OpcoesDoCadernoDosMoveis,
        selecao: &SelecaoDeMoveis,
    ) -> Result<PreviaDoCadernoDosMoveis, String> {
        self.preparar_caderno_dos_moveis(opcoes, selecao)
            .executar()
            .map(|pronto| pronto.previa)
    }

    /// Aplica o caderno calculado por [`TrabalhoDoCadernoDosMoveis::executar`], num passo só (com desfazer). Se o
    /// projeto mudou desde o preparo (versão diferente) ou se o pronto é de outra sessão (identidade diferente),
    /// erro e nada muda. Os dados do escritório não entram na versão: mudá-los depois da prévia não a invalida, e o
    /// pronto leva os que estavam no preparo. Sem o erro, é o mesmo que [`Sessao::gerar_caderno_dos_moveis`] faz com as mesmas opções
    /// e a mesma seleção.
    pub fn aplicar_caderno_dos_moveis_pronto(
        &mut self,
        pronto: &CadernoDosMoveisPronto,
    ) -> Result<ResultadoAplicacao, String> {
        if pronto.versao != self.versao_do_projeto() || pronto.identidade != self.identidade() {
            return Err(ERRO_PROJETO_MUDOU.to_owned());
        }
        self.aplicar_plano_dos_moveis(&pronto.plano)
    }

    /// Gera o caderno dos móveis com estas opções e esta seleção, num passo só (com desfazer). As
    /// pranchas editadas à mão são preservadas; as de móveis desmarcados saem.
    pub fn gerar_caderno_dos_moveis(
        &mut self,
        opcoes: &OpcoesDoCadernoDosMoveis,
        selecao: &SelecaoDeMoveis,
    ) -> Result<ResultadoAplicacao, String> {
        let dados = self.dados_do_carimbo_do_caderno();
        let plano = caderno::gerar_caderno_dos_moveis(self.projeto(), opcoes, selecao, &dados);
        exigir_moveis(&plano)?;
        self.aplicar_plano_dos_moveis(&plano)
    }

    /// O miolo comum de gerar e de aplicar o pronto: aplica o plano num passo só e escreve a mensagem da sessão.
    fn aplicar_plano_dos_moveis(
        &mut self,
        plano: &PlanoDoCadernoDosMoveis,
    ) -> Result<ResultadoAplicacao, String> {
        let antes = pranchas_do_caderno_dos_moveis(self.projeto());
        let resultado =
            self.aplicar_no_projeto(|projeto| caderno::aplicar_caderno_dos_moveis(projeto, plano))?;
        let (_, editadas_que_ficam) =
            saidas_do_caderno_dos_moveis(&antes, self.projeto(), &resultado.pranchas_criadas);
        self.mensagem = mensagem_do_caderno_dos_moveis(
            resultado.pranchas_criadas.len(),
            editadas_que_ficam,
            &resultado.avisos,
            plano.avisos_omitidos,
        );
        Ok(resultado)
    }

    /// Os móveis do caderno dos móveis, na ordem dele, com o número do texto do caderno e o ambiente. Só lê.
    pub fn moveis_para_o_caderno(&self) -> Vec<MovelParaOCaderno> {
        let projeto = self.projeto();
        caderno::moveis_do_caderno(projeto, &SelecaoDeMoveis::Todos)
            .into_iter()
            .map(|m| {
                let ambiente = projeto
                    .moveis()
                    .obter(m.movel)
                    .map(|movel| movel.ambiente)
                    .filter(|id| projeto.ambientes().obter(*id).is_some());
                MovelParaOCaderno {
                    movel: m.movel,
                    numero: m.numero,
                    nome: m.nome,
                    ambiente,
                    nome_do_ambiente: m.ambiente,
                    sem_pecas: m.sem_pecas,
                }
            })
            .collect()
    }

    /// As pranchas do caderno dos móveis, em ordem de número, inclusive as editadas à mão. Só lê.
    pub fn pranchas_do_caderno_dos_moveis(&self) -> Vec<Id<Prancha>> {
        let projeto = self.projeto();
        let mut ids = pranchas_do_caderno_dos_moveis(projeto);
        ids.sort_by_key(|id| projeto.obter(*id).map(|p| p.numero));
        ids
    }

    /// As pendências do caderno dos móveis do projeto como está agora (as mesmas que a tela abre). Só lê.
    pub fn pendencias_do_caderno_dos_moveis(&self) -> Vec<Pendencia> {
        caderno::pendencias_do_caderno(self.projeto(), TipoDeCaderno::Marcenaria)
    }
}

impl Sessao {
    /// Gera o caderno de pranchas de arquitetura a partir do modelo, num passo só. As pranchas
    /// editadas pela pessoa são preservadas (ver [`caderno::aplicar_com_registro`]).
    pub fn gerar_caderno_arquitetura(
        &mut self,
        opcoes: &OpcoesDoCaderno,
    ) -> Result<ResultadoAplicacao, String> {
        // PR 9b, item 4: o carimbo de cada prancha leva os dados do escritório e o carimbo da
        // empresa, se há.
        let dados = self.dados_do_carimbo_do_caderno();
        let plano = caderno::gerar_com_dados(self.projeto(), opcoes, &dados);
        let resultado =
            self.aplicar_no_projeto(|projeto| caderno::aplicar_com_registro(projeto, &plano))?;
        self.mensagem = format!(
            "Caderno gerado: {} prancha(s) nova(s), {} preservada(s).{}",
            resultado.pranchas_criadas.len(),
            resultado.pranchas_preservadas.len(),
            aviso_de_versao_anterior(resultado.pranchas_de_versao_anterior.len()),
        );
        // R4: os avisos da geração também vão para a mensagem da sessão (a tela os mostra).
        for aviso in &resultado.avisos {
            self.mensagem.push_str(&format!(" Aviso: {aviso}"));
        }
        Ok(resultado)
    }

    /// Exporta os quantitativos do projeto para uma pasta nova dentro de `destino_pai`. Só lê o
    /// projeto. Devolve o caminho da pasta criada.
    pub fn exportar_quantitativos(
        &self,
        perfil: &PerfilQuantitativos,
        destino_pai: &Path,
        data: &str,
    ) -> Result<PathBuf, String> {
        let exportacao =
            quantitativos::exportar::exportar(self.projeto(), perfil).map_err(|e| e.to_string())?;
        quantitativos::exportar::gravar_pasta(
            destino_pai,
            &nome_da_obra(self),
            perfil,
            data,
            &exportacao,
        )
        .map_err(|e| format!("não gravei a exportação: {e}"))
    }

    /// Exporta o projeto para IFC4 conforme o perfil (com autor e escritório já escritos nele) e
    /// grava a pasta nova dentro de `destino_pai`. `instante_unix` vai no cabeçalho do arquivo.
    pub fn exportar_ifc(
        &self,
        perfil: &PerfilIfc,
        instante_unix: i64,
        destino_pai: &Path,
    ) -> Result<PathBuf, String> {
        let exportacao = ifc::exportar::exportar(self.projeto(), perfil, instante_unix)
            .map_err(|e| e.to_string())?;
        ifc::exportar::gravar_pasta(destino_pai, &nome_da_obra(self), perfil, &exportacao)
            .map_err(|e| format!("não gravei a exportação: {e}"))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Nivel, Projeto};

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pasta = std::env::temp_dir().join(format!(
            "axiordos-saidas-{nome}-{}-{agora}",
            std::process::id()
        ));
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    fn sessao_com_nivel() -> Sessao {
        let mut projeto = Projeto::novo("Casa teste");
        projeto
            .transacao("nível", |tx| {
                tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .unwrap();
        Sessao::com_projeto(projeto)
    }

    #[test]
    fn texto_das_fichas_com_uma_varias_e_mais_de_oito() {
        let nums = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        assert_eq!(texto_das_fichas(&nums(&["3"])), "ficha da peça 3");
        assert_eq!(
            texto_das_fichas(&nums(&["sem número"])),
            "ficha da peça sem número"
        );
        assert_eq!(
            texto_das_fichas(&nums(&["3", "4"])),
            "fichas das peças 3 e 4"
        );
        assert_eq!(
            texto_das_fichas(&nums(&["3", "4", "7"])),
            "fichas das peças 3, 4 e 7"
        );
        let nove = nums(&["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
        assert_eq!(
            texto_das_fichas(&nove),
            "fichas das peças 1, 2, 3, 4, 5, 6, 7, 8 e mais 1"
        );
    }

    #[test]
    fn perfis_de_fabrica_tem_padrao_em_cada_saida() {
        assert!(!perfis_de_quantitativos().is_empty());
        assert!(!perfis_de_ifc().is_empty());
    }

    #[test]
    fn caderno_entra_no_historico_e_o_desfazer_o_tira() {
        let mut sessao = sessao_com_nivel();
        let antes = sessao.projeto().pranchas().len();
        sessao
            .gerar_caderno_arquitetura(&OpcoesDoCaderno::default())
            .expect("o caderno gera do modelo");
        assert!(
            sessao.pode_desfazer(),
            "o caderno tem que entrar no desfazer"
        );
        assert_eq!(
            sessao.desfazer().as_deref(),
            Some("Gerar caderno de arquitetura")
        );
        assert_eq!(sessao.projeto().pranchas().len(), antes);
    }

    #[test]
    fn previa_lista_as_pranchas_que_a_geracao_cria_sem_mudar_o_projeto() {
        let sessao = sessao_com_nivel();
        let antes = sessao.projeto().pranchas().len();
        let previa = sessao
            .previa_do_caderno(&OpcoesDoCaderno::default())
            .expect("prévia do caderno");
        assert_eq!(
            sessao.projeto().pranchas().len(),
            antes,
            "a prévia não muda o projeto"
        );
        assert!(!sessao.pode_desfazer(), "a prévia não entra no desfazer");
        assert!(!previa.pranchas.is_empty());

        // A geração de verdade cria as mesmas pranchas, com o mesmo nome e a mesma folha.
        let mut gerada = sessao_com_nivel();
        let res = gerada
            .gerar_caderno_arquitetura(&OpcoesDoCaderno::default())
            .expect("o caderno gera do modelo");
        assert_eq!(previa.pranchas.len(), res.pranchas_criadas.len());
        for (linha, id) in previa.pranchas.iter().zip(res.pranchas_criadas) {
            let p = gerada.projeto().obter(id).expect("prancha gerada");
            assert_eq!(linha.nome, p.nome);
            assert_eq!(linha.folha, p.formato.rotulo());
            // A prancha de Quadros não mostra vista; as demais mostram ao menos uma.
            if linha.nome != "Quadros" {
                assert!(
                    linha.vistas >= 1,
                    "{} mostra ao menos uma vista",
                    linha.nome
                );
            }
        }
    }

    #[test]
    fn previa_mostra_a_escala_fixa_pedida() {
        let sessao = sessao_com_nivel();
        let mut opcoes = OpcoesDoCaderno::default();
        opcoes.vistas.planta.escala = cad2d::caderno::EscalaPedida::Fixa(50);
        let previa = sessao.previa_do_caderno(&opcoes).expect("prévia");
        let plantas: Vec<_> = previa
            .pranchas
            .iter()
            .filter(|l| l.nome.starts_with("Planta - "))
            .collect();
        assert!(!plantas.is_empty(), "o modelo tem plantas");
        for linha in plantas {
            assert_eq!(linha.escala, "1:50", "{} sai em 1:50", linha.nome);
        }
    }

    #[test]
    fn caderno_copia_os_dados_do_escritorio_para_o_carimbo_de_cada_prancha() {
        let mut sessao = sessao_com_nivel();
        sessao.escolher_dados_do_escritorio(crate::configuracao::DadosDoEscritorio {
            nome: "  Atelier Sessão  ".to_owned(),
            registro: "CAU 7".to_owned(),
            ..Default::default()
        });
        sessao
            .gerar_caderno_arquitetura(&OpcoesDoCaderno::default())
            .expect("o caderno gera do modelo");
        let pranchas: Vec<_> = sessao.projeto().pranchas().iter().collect();
        assert!(!pranchas.is_empty(), "o caderno gera pranchas");
        for (_, p) in pranchas {
            assert_eq!(
                p.carimbo.campos.get("ESCRITORIO").map(String::as_str),
                Some("Atelier Sessão"),
                "prancha {} leva o escritório (aparado)",
                p.nome
            );
            assert_eq!(
                p.carimbo.campos.get("REGISTRO").map(String::as_str),
                Some("CAU 7")
            );
        }
    }

    #[test]
    fn exportacao_de_quantitativos_grava_pasta_nova() {
        let sessao = sessao_com_nivel();
        let destino = pasta_de_teste("quant");
        let perfil = perfis_de_quantitativos().remove(0);
        let pasta = sessao
            .exportar_quantitativos(&perfil, &destino, "2026-12-14")
            .expect("exporta");
        assert!(pasta.is_dir());
        assert!(pasta.join("resumo.txt").is_file());
        let _ = std::fs::remove_dir_all(&destino);
    }

    #[test]
    fn exportacao_de_ifc_grava_arquivo_ifc() {
        let sessao = sessao_com_nivel();
        let destino = pasta_de_teste("ifc");
        let mut perfil = perfis_de_ifc().remove(0);
        perfil.autoria.autor = "Arquiteta teste".into();
        perfil.autoria.organizacao = "Escritorio teste".into();
        let pasta = sessao
            .exportar_ifc(&perfil, 1_800_000_000, &destino)
            .expect("exporta");
        let ifc_gravado = pasta.join(ifc::NOME_DO_IFC);
        assert!(ifc_gravado.is_file());
        let texto = std::fs::read_to_string(&ifc_gravado).unwrap();
        assert!(
            texto.contains("Escritorio teste"),
            "o escritório vai para o arquivo"
        );
        let _ = std::fs::remove_dir_all(&destino);
    }
}

/// R12: o aviso das pranchas de uma versão anterior do caderno, mantidas ao lado das novas (vazio
/// se não há nenhuma).
pub fn aviso_de_versao_anterior(quantidade: usize) -> String {
    if quantidade == 0 {
        String::new()
    } else {
        format!(
            " {quantidade} prancha(s) de uma versão anterior do caderno foram mantidas ao lado das novas: confira-as e apague as que não quiser."
        )
    }
}

#[cfg(test)]
mod testes_aviso_de_versao_anterior {
    use super::aviso_de_versao_anterior;

    /// R12: sem pranchas de versão anterior não há aviso; com elas, o aviso diz quantas.
    #[test]
    fn aviso_so_aparece_quando_ha_pranchas_de_versao_anterior() {
        assert_eq!(aviso_de_versao_anterior(0), "");
        let aviso = aviso_de_versao_anterior(2);
        assert!(aviso.contains("2 prancha(s)"), "{aviso}");
        assert!(aviso.contains("versão anterior"), "{aviso}");
    }
}
