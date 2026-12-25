//! As saídas do Modo Arquitetura (B4): o caderno de pranchas gerado do modelo, a exportação de
//! quantitativos e a exportação de IFC4. O caderno muda o projeto, em um passo só (com desfazer e
//! com o registro na fila de gravação). As duas exportações só leem o projeto e gravam uma pasta
//! nova no destino escolhido.
//!
//! Os perfis vêm de fábrica (`perfis_de_fabrica()` de cada pacote): o primeiro de cada lista é o
//! padrão da tela. A tela troca o autor e o escritório no IFC sobre uma cópia do perfil.

use std::path::{Path, PathBuf};

use cad2d::caderno::{
    self, DadosDoCarimboDoCaderno, MovelNoCaderno, OpcoesDoCaderno, OpcoesDoCadernoDosMoveis,
    Pendencia, PlanoDoCadernoDosMoveis, ResultadoAplicacao, SelecaoDeMoveis, TipoDeCaderno,
};
use ifc::PerfilIfc;
use modelo::{Id, Prancha, Projeto};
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
/// caderno aplicado (M5b, correções 4, item 5).
fn retituladas_do_caderno_dos_moveis(
    antes: &Projeto,
    depois: &Projeto,
    preservadas: &[Id<Prancha>],
) -> usize {
    preservadas
        .iter()
        .filter(|id| {
            antes.obter(**id).is_some_and(|p| {
                caderno::caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Marcenaria)
            })
        })
        .filter(|id| titulos_da_prancha(antes, **id) != titulos_da_prancha(depois, **id))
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

impl Sessao {
    /// A prévia do caderno dos móveis com estas opções e esta seleção: as pranchas que a geração
    /// criaria, com avisos, pendências, móveis, quantas saem e quantas editadas ficam. Aplica o plano
    /// numa **cópia** do projeto, então o projeto e o histórico não mudam.
    pub fn previa_do_caderno_dos_moveis(
        &self,
        opcoes: &OpcoesDoCadernoDosMoveis,
        selecao: &SelecaoDeMoveis,
    ) -> Result<PreviaDoCadernoDosMoveis, String> {
        let dados = self.dados_do_carimbo_do_caderno();
        let plano = caderno::gerar_caderno_dos_moveis(self.projeto(), opcoes, selecao, &dados);
        exigir_moveis(&plano)?;
        let antes = pranchas_do_caderno_dos_moveis(self.projeto());
        let mut copia = self.projeto().clone();
        let (resultado, _) =
            caderno::aplicar_caderno_dos_moveis(&mut copia, &plano).map_err(|e| e.to_string())?;
        let (saem, editadas_que_ficam) =
            saidas_do_caderno_dos_moveis(&antes, &copia, &resultado.pranchas_criadas);
        let retituladas = retituladas_do_caderno_dos_moveis(
            self.projeto(),
            &copia,
            &resultado.pranchas_preservadas,
        );
        let mut pranchas = Vec::with_capacity(resultado.pranchas_criadas.len());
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
            pranchas.extend(linha_da_previa(
                &copia,
                *id,
                vistas,
                pendencias,
                TipoDeCaderno::Marcenaria.campo_nao_cabe(),
            ));
        }
        Ok(PreviaDoCadernoDosMoveis {
            pranchas,
            avisos: resultado.avisos,
            pendencias: plano.plano.pendencias,
            moveis: plano.moveis,
            avisos_omitidos: plano.avisos_omitidos,
            saem,
            editadas_que_ficam,
            retituladas,
        })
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
        let antes = pranchas_do_caderno_dos_moveis(self.projeto());
        let resultado = self
            .aplicar_no_projeto(|projeto| caderno::aplicar_caderno_dos_moveis(projeto, &plano))?;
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
