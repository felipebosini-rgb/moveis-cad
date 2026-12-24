//! O perfil em arquivo (`.axperfil`) na tela "Exportar para fabricação": abrir um arquivo de perfil, dar
//! nome, aceitar (cria um perfil novo da empresa) e salvar o perfil escolhido num arquivo.
//!
//! As contas moram no pacote (`fabricacao::arquivo_de_perfil` lê, confere e escreve o arquivo). Aqui: os
//! textos, os nomes, a gravação e o que muda na [`TelaDeExportacao`]. Nada é gravado antes do "Importar", e
//! o arquivo que o programa recusaria ele mesmo não é salvo: o texto é conferido antes de escolher o lugar.

use std::path::{Path, PathBuf};

use fabricacao::arquivo_de_perfil::NOME_MAXIMO;
use fabricacao::{
    ErroDoArquivoDePerfil, PerfilDoArquivo, arquivo_do_perfil, ler_arquivo_de_perfil,
};

use crate::exportacao_ui::{TelaDeExportacao, texto_do_erro_do_catalogo, texto_do_problema};
use crate::maquina_ui::{com_a_extensao, ler_limitado};
use crate::tabelas_disco::gravar_atomico;

/// Extensão do arquivo de perfil, sem ponto.
const EXTENSAO: &str = "axperfil";

/// Como o programa diz por que o arquivo não entrou: cada problema numa linha, e a conta dos que sobram.
fn texto_da_recusa(e: &ErroDoArquivoDePerfil) -> String {
    match e {
        ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
            let mut texto = "o perfil do arquivo tem problemas:".to_owned();
            for p in primeiros {
                texto.push_str("\n• ");
                texto.push_str(&texto_do_problema(p));
            }
            if *outros > 0 {
                texto.push_str(&format!("\n• e mais {outros}"));
            }
            texto
        }
        outro => outro.to_string(),
    }
}

impl TelaDeExportacao {
    /// Lê o arquivo escolhido e o guarda até a pessoa aceitar ou cancelar. Recusado (ruim, grande demais,
    /// de máquina, com problema), nada fica guardado.
    pub fn abrir_perfil(&mut self, caminho: &Path) -> Result<&PerfilDoArquivo, String> {
        self.importacao_de_perfil = None;
        let bytes = ler_limitado(caminho)?;
        let arquivo = ler_arquivo_de_perfil(&bytes).map_err(|e| texto_da_recusa(&e))?;
        Ok(self.importacao_de_perfil.insert(arquivo))
    }

    /// Se o nome serve para um perfil novo da empresa, e o texto dessa situação.
    pub fn situacao_do_nome(&self, nome: &str) -> (bool, String) {
        let nome = nome.trim();
        if nome.is_empty() {
            return (false, "Escreva um nome para o perfil.".to_owned());
        }
        if nome.chars().count() > NOME_MAXIMO {
            return (false, format!("Use até {NOME_MAXIMO} caracteres no nome."));
        }
        match self.catalogo.buscar(nome) {
            Some(existente) if self.catalogo.e_de_fabrica(nome) => (
                false,
                format!(
                    "\"{}\" é o nome de um perfil de fábrica: escreva outro.",
                    existente.identificacao.nome
                ),
            ),
            Some(existente) => (
                false,
                format!(
                    "Já existe um perfil da empresa chamado \"{}\": escreva outro. Importar nunca troca um perfil seu.",
                    existente.identificacao.nome
                ),
            ),
            None => (
                true,
                "Cria um perfil novo da empresa. Os seus perfis não mudam.".to_owned(),
            ),
        }
    }

    /// O nome aparado, se estiver livre; senão, o nome com ` 2`, ` 3`… até achar um livre. Os 70 primeiros
    /// caracteres bastam para o sufixo caber nos 80.
    pub fn nome_livre(&self, nome: &str) -> String {
        let nome = nome.trim();
        if self.catalogo.buscar(nome).is_none() {
            return nome.to_owned();
        }
        let base: String = nome
            .chars()
            .take(70)
            .collect::<String>()
            .trim_end()
            .to_owned();
        let mut n: u32 = 2;
        loop {
            let candidato = format!("{base} {n}");
            if self.catalogo.buscar(&candidato).is_none() {
                return candidato;
            }
            n += 1;
        }
    }

    /// Aceita o arquivo à espera como perfil novo `nome`: monta, grava e escolhe. O nome é conferido de
    /// novo aqui, porque `salvar` trocaria um perfil de mesmo nome. Com erro, nem o catálogo, nem o disco,
    /// nem o perfil escolhido mudam, e o arquivo continua à espera. Se havia mudança pendente de gravação,
    /// ela pode ter ido para o disco mesmo com o erro (ver `CatalogoDePerfis::incluir_e_gravar`).
    pub fn aceitar_perfil(&mut self, nome: &str) -> Result<(), String> {
        let arquivo = self
            .importacao_de_perfil
            .as_ref()
            .ok_or_else(|| "escolha o arquivo do perfil de novo".to_owned())?;
        let (livre, situacao) = self.situacao_do_nome(nome);
        if !livre {
            return Err(situacao);
        }
        let mut perfil = arquivo.perfil.clone();
        perfil.identificacao.nome = nome.trim().to_owned();
        // A grafia do sistema é a do catálogo de quem recebe: o código se busca por texto exato.
        let sistema =
            self.grafia_do_sistema(perfil.identificacao.sistema_codigo_externo.as_deref());
        perfil.identificacao.sistema_codigo_externo = sistema;
        let (perfil, aviso) = match &self.pasta {
            Some(pasta) => (
                self.catalogo
                    .incluir_e_gravar(perfil, pasta)
                    .map_err(|e| texto_do_erro_do_catalogo(&e))?,
                "",
            ),
            None => (
                self.catalogo
                    .salvar(perfil)
                    .map_err(|e| texto_do_erro_do_catalogo(&e))?,
                " Não achei a pasta de configuração: vale só até fechar o programa.",
            ),
        };
        self.importacao_de_perfil = None;
        // A lista do fornecedor não foi testada aqui: a central pode aceitar outra coisa.
        let lista = if perfil.identificacao.saidas.lista {
            " A lista dele ainda não foi testada aqui: confira no programa da central antes de mandar o pedido."
        } else {
            ""
        };
        let nome = perfil.identificacao.nome.clone();
        self.usar(perfil)?;
        self.resultado = format!(
            "Perfil \"{nome}\" importado. Use \"Verificar\" para conferir o projeto.{lista}{aviso}"
        );
        Ok(())
    }

    /// O perfil escolhido agora, pronto para gravar. O texto é conferido aqui, antes de escolher o arquivo.
    pub fn perfil_para_salvar(&self) -> Result<PerfilParaSalvar, String> {
        let perfil = self.perfil();
        Ok(PerfilParaSalvar {
            nome: perfil.identificacao.nome.clone(),
            texto: arquivo_do_perfil(perfil).map_err(|e| texto_da_recusa(&e))?,
            com_marca: perfil.situacao_do_teste.is_some(),
        })
    }
}

/// O perfil, o nome e se ele tem marca de teste, fixados antes do diálogo do sistema: quem trocar de perfil
/// com ele aberto não troca o que vai para o arquivo.
pub struct PerfilParaSalvar {
    nome: String,
    texto: String,
    com_marca: bool,
}

impl PerfilParaSalvar {
    /// Grava no arquivo escolhido. Se a extensão foi acrescentada e já há arquivo com esse nome, não grava:
    /// o diálogo do sistema só perguntou pelo nome sem a extensão. Com erro, o arquivo que estava no lugar
    /// continua lá.
    pub fn gravar(&self, caminho: &Path) -> Result<PathBuf, String> {
        let escolhido = caminho.to_path_buf();
        let destino = com_a_extensao(escolhido.clone(), EXTENSAO);
        if destino != escolhido && destino.exists() {
            return Err(format!(
                "já existe um arquivo em «{}»: escolha outro nome",
                destino.display()
            ));
        }
        gravar_atomico(&destino, self.texto.as_bytes())
            .map_err(|e| format!("não deu para gravar «{}»: {e}", destino.display()))?;
        Ok(destino)
    }

    /// O texto do resultado. A marca de teste não vai no arquivo, e a pessoa precisa saber disso.
    pub fn resultado(&self, onde: &Path) -> String {
        let mut texto = format!("Perfil salvo em {}.", onde.display());
        if self.com_marca {
            texto.push_str(" A marca de teste não vai no arquivo: quem importar testa de novo.");
        }
        texto
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs::File;

    use catalogo::CatalogoDaEmpresa;
    use fabricacao::Perfil;
    use fabricacao::perfil::{SituacaoDoTeste, perfis_de_fabrica};
    use fabricacao::perfis_da_empresa::CatalogoDePerfis;
    use modelo::Medida;
    use serde_json::Value;

    const GENERICA: &str = include_str!("../../fabricacao/tests/dados/maquina-generica.axmaq");

    fn pasta_temp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-perf-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("pasta de teste");
        p
    }

    fn tela(pasta: &Path) -> TelaDeExportacao {
        TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta.join("perfis")))
    }

    /// A Cortecloud de fábrica com outro nome, para virar o arquivo de teste.
    fn cortecloud_com_nome(nome: &str) -> Perfil {
        let mut p = perfis_de_fabrica()[4].clone();
        p.identificacao.nome = nome.to_owned();
        p
    }

    /// Grava o arquivo de um perfil (sem marca) com uma mudança no perfil.
    fn arquivo_do_perfil_de_teste(
        pasta: &Path,
        nome: &str,
        mudar: impl FnOnce(&mut Perfil),
    ) -> PathBuf {
        let mut perfil = cortecloud_com_nome(nome);
        mudar(&mut perfil);
        let caminho = pasta.join(format!("{nome}.axperfil"));
        std::fs::write(&caminho, arquivo_do_perfil(&perfil).expect("escreve")).expect("grava");
        caminho
    }

    /// Grava o arquivo da Cortecloud com uma mudança no JSON, para o que o programa não deixaria escrever.
    fn arquivo_com_json(pasta: &Path, mudar: impl FnOnce(&mut Value)) -> PathBuf {
        let texto = arquivo_do_perfil(&cortecloud_com_nome("Central Norte")).expect("escreve");
        let mut json: Value = serde_json::from_str(&texto).expect("json");
        mudar(&mut json);
        let caminho = pasta.join("perfil-mudado.axperfil");
        std::fs::write(&caminho, json.to_string()).expect("grava");
        caminho
    }

    /// Todos os arquivos de uma pasta, com o conteúdo: para ver que nada mudou no disco.
    fn conteudo_da_pasta(pasta: &Path) -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(pasta)
            .expect("pasta")
            .map(|e| {
                let e = e.expect("entrada");
                let nome = e.file_name().to_string_lossy().into_owned();
                (nome, std::fs::read(e.path()).expect("lê"))
            })
            .collect()
    }

    /// Um catálogo com uma chapa (MDF-B18) que tem código no sistema dado.
    fn catalogo_com_sistema(sistema: &str) -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![modelo::Material {
                nome: "MDF Branco 18".into(),
                codigo: "MDF-B18".into(),
                revisao: 1,
                codigos_externos: BTreeMap::from([(sistema.to_owned(), "L-1".to_owned())]),
                tipo: modelo::TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(180),
                    comprimento: Medida::de_decimos(27500),
                    largura: Medida::de_decimos(18500),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: None,
                textura: None,
                aparencia: None,
            }],
            ..CatalogoDaEmpresa::default()
        }
    }

    #[test]
    fn importar_cria_grava_e_escolhe_o_perfil() {
        let raiz = pasta_temp("criar");
        let caminho = arquivo_do_perfil_de_teste(&raiz, "Central Norte", |_| {});
        let mut t = tela(&raiz);
        t.abrir_perfil(&caminho).expect("lê");
        // Nada foi gravado nem mudou antes do "Importar".
        assert!(!raiz.join("perfis").exists());
        assert_eq!(t.rotulos().len(), 6);
        t.aceitar_perfil("Central Norte").expect("importa");
        assert_eq!(t.rotulos().len(), 7);
        assert_eq!(t.nome_do_perfil(), "Central Norte");
        let lido = CatalogoDePerfis::carregar_de(&raiz.join("perfis"));
        assert_eq!(lido.empresa(), [t.perfil().clone()]);
        assert_eq!(
            t.resultado,
            "Perfil \"Central Norte\" importado. Use \"Verificar\" para conferir o projeto. A lista dele ainda não foi testada aqui: confira no programa da central antes de mandar o pedido."
        );
        // Aceitar de novo, sem arquivo à espera, não importa de novo.
        assert!(t.aceitar_perfil("Central Norte 2").is_err());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn nome_que_existe_nunca_troca() {
        let raiz = pasta_temp("nome-existe");
        let caminho = arquivo_do_perfil_de_teste(&raiz, "Central Norte", |_| {});
        let mut t = tela(&raiz);
        t.abrir_perfil(&caminho).expect("lê");
        t.aceitar_perfil("Central Norte").expect("importa");
        // A da empresa passa a ter 3 casas decimais, gravada no disco.
        let mut mudada = t.perfil().clone();
        mudada.medidas.casas_decimais = 3;
        t.catalogo
            .incluir_e_gravar(mudada, &raiz.join("perfis"))
            .expect("grava");
        let antes = conteudo_da_pasta(&raiz.join("perfis"));

        let (livre, texto) = t.situacao_do_nome(" central norte ");
        assert!(!livre);
        assert_eq!(
            texto,
            "Já existe um perfil da empresa chamado \"Central Norte\": escreva outro. Importar nunca troca um perfil seu."
        );
        let (livre, texto) = t.situacao_do_nome("cortecloud");
        assert!(!livre);
        assert_eq!(
            texto,
            "\"Cortecloud\" é o nome de um perfil de fábrica: escreva outro."
        );

        t.abrir_perfil(&caminho).expect("lê de novo");
        assert!(t.aceitar_perfil(" central norte ").is_err());
        assert!(t.aceitar_perfil("cortecloud").is_err());
        assert_eq!(conteudo_da_pasta(&raiz.join("perfis")), antes);
        let da_empresa = t
            .catalogo
            .empresa()
            .iter()
            .find(|p| p.identificacao.nome == "Central Norte")
            .expect("continua lá");
        assert_eq!(da_empresa.medidas.casas_decimais, 3);

        // O arquivo continua à espera: com um nome livre, entra.
        let livre = t.nome_livre("Central Norte");
        assert_eq!(livre, "Central Norte 2");
        t.aceitar_perfil(&livre).expect("entra com outro nome");
        assert_eq!(t.nome_do_perfil(), "Central Norte 2");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn nome_livre_acha_o_proximo() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert_eq!(t.nome_livre("  Central Norte  "), "Central Norte");
        assert_eq!(t.nome_livre("Cortecloud"), "Cortecloud 2");
        t.catalogo
            .duplicar("Cortecloud", "Cortecloud 2")
            .expect("duplica");
        assert_eq!(t.nome_livre("Cortecloud"), "Cortecloud 3");
        // Um nome de 80 letras já usado: 70 letras e ` 2`.
        let longo = "ç".repeat(80);
        t.catalogo.duplicar("Cortecloud", &longo).expect("duplica");
        assert_eq!(t.nome_livre(&longo), format!("{} 2", "ç".repeat(70)));
    }

    #[test]
    fn nome_vazio_ou_comprido_nao_vale() {
        let t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert_eq!(
            t.situacao_do_nome(" "),
            (false, "Escreva um nome para o perfil.".to_owned())
        );
        assert!(t.situacao_do_nome(&"a".repeat(80)).0);
        assert_eq!(
            t.situacao_do_nome(&"a".repeat(81)),
            (false, "Use até 80 caracteres no nome.".to_owned())
        );
    }

    #[test]
    fn falha_ao_gravar_nao_muda_nada() {
        let raiz = pasta_temp("falha");
        let caminho = arquivo_do_perfil_de_teste(&raiz, "Central Norte", |_| {});
        // Um arquivo no lugar da pasta de perfis: não há como gravar.
        std::fs::write(raiz.join("perfis"), "x").expect("arquivo");
        let mut t = tela(&raiz);
        let antes = (t.rotulos(), t.nome_do_perfil().to_owned());
        t.abrir_perfil(&caminho).expect("lê");
        let erro = t.aceitar_perfil("Central Norte").expect_err("sem disco");
        assert!(erro.contains("gravar"), "{erro}");
        assert_eq!((t.rotulos(), t.nome_do_perfil().to_owned()), antes);
        assert_eq!(
            std::fs::read_to_string(raiz.join("perfis")).expect("lê"),
            "x"
        );
        // O arquivo continua à espera: resolvido o disco, dá para aceitar.
        std::fs::remove_file(raiz.join("perfis")).expect("tira");
        t.aceitar_perfil("Central Norte").expect("agora grava");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn arquivo_ruim_nao_fica_guardado() {
        let raiz = pasta_temp("ruim");
        let mut t = tela(&raiz);
        let recusa = |t: &mut TelaDeExportacao, c: &Path, trecho: &str| {
            let erro = t.abrir_perfil(c).expect_err("recusado").to_owned();
            assert!(erro.contains(trecho), "{erro}");
            assert!(t.importacao_de_perfil.is_none());
            assert!(t.aceitar_perfil("X").is_err());
        };
        recusa(
            &mut t,
            &raiz.join("nao-existe.axperfil"),
            "não deu para ler",
        );
        recusa(&mut t, &raiz, "não é um arquivo");
        let ruim = raiz.join("ruim.axperfil");
        std::fs::write(&ruim, "{").expect("grava");
        recusa(&mut t, &ruim, "estragado");
        // Esparso, de 8 GB: a leitura para no limite.
        let grande = raiz.join("grande.axperfil");
        let f = File::create(&grande).expect("cria");
        f.set_len(8 << 30).expect("tamanho");
        recusa(&mut t, &grande, "1 MB");
        let maquina = raiz.join("maquina.axmaq");
        std::fs::write(&maquina, GENERICA).expect("grava");
        recusa(&mut t, &maquina, "Importar máquina");
        let casas = arquivo_com_json(&raiz, |j| {
            j["perfil"]["medidas"]["casas_decimais"] = 9.into();
        });
        recusa(&mut t, &casas, "• Casas decimais: ");

        // Depois de um arquivo bom aberto, um ruim deixa a importação vazia.
        let bom = arquivo_do_perfil_de_teste(&raiz, "Central Norte", |_| {});
        t.abrir_perfil(&bom).expect("lê o bom");
        assert!(t.importacao_de_perfil.is_some());
        recusa(&mut t, &ruim, "estragado");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn importar_usa_a_grafia_do_catalogo() {
        let raiz = pasta_temp("grafia");
        let caminho = arquivo_do_perfil_de_teste(&raiz, "Central Leo", |p| {
            p.identificacao.sistema_codigo_externo = Some("leo (sp)".to_owned());
        });
        let mut t = tela(&raiz);
        t.ler_sistemas_do_catalogo(&catalogo_com_sistema("Leo (SP)"));
        t.abrir_perfil(&caminho).expect("lê");
        t.aceitar_perfil("Central Leo").expect("importa");
        let lido = CatalogoDePerfis::carregar_de(&raiz.join("perfis"));
        assert_eq!(
            lido.empresa()[0]
                .identificacao
                .sistema_codigo_externo
                .as_deref(),
            Some("Leo (SP)")
        );

        // Sem o sistema no catálogo, fica a grafia do arquivo.
        let outra = pasta_temp("grafia-sem");
        let caminho = arquivo_do_perfil_de_teste(&outra, "Central Leo", |p| {
            p.identificacao.sistema_codigo_externo = Some("leo (sp)".to_owned());
        });
        let mut t = tela(&outra);
        t.abrir_perfil(&caminho).expect("lê");
        t.aceitar_perfil("Central Leo").expect("importa");
        assert_eq!(
            t.perfil().identificacao.sistema_codigo_externo.as_deref(),
            Some("leo (sp)")
        );

        // Arquivo sem sistema: continua sem.
        let sem = arquivo_do_perfil_de_teste(&outra, "Central Sem", |p| {
            p.identificacao.sistema_codigo_externo = None;
        });
        t.abrir_perfil(&sem).expect("lê");
        t.aceitar_perfil("Central Sem").expect("importa");
        assert_eq!(t.perfil().identificacao.sistema_codigo_externo, None);
        let _ = std::fs::remove_dir_all(&raiz);
        let _ = std::fs::remove_dir_all(&outra);
    }

    #[test]
    fn salvar_e_importar_de_volta() {
        let raiz = pasta_temp("ida-e-volta");
        let mut t = tela(&raiz);
        t.escolher(3).expect("o CNC de exemplo");
        let mut marcado = t.perfil().clone();
        marcado.situacao_do_teste = Some(SituacaoDoTeste {
            texto: "Cortou a lista na serra".to_owned(),
            data: "2026-12-20".to_owned(),
            quem: "Ana Souza".to_owned(),
        });
        t.usar(marcado.clone()).expect("usa");
        let para = t.perfil_para_salvar().expect("texto");
        // Trocar de perfil depois de preparar o arquivo não troca o que sai.
        t.escolher(0).expect("outro perfil");
        let salvo = para.gravar(&raiz.join("saida")).expect("grava");
        assert_eq!(salvo, raiz.join("saida.axperfil"));
        assert_eq!(
            para.resultado(&salvo),
            format!(
                "Perfil salvo em {}. A marca de teste não vai no arquivo: quem importar testa de novo.",
                salvo.display()
            )
        );
        let texto = std::fs::read_to_string(&salvo).expect("lê");
        assert!(!texto.contains("Ana Souza") && !texto.contains("situacao_do_teste"));

        // Importado: igual ao original sem a marca, com o nome novo e a versão que a parte pede.
        t.abrir_perfil(&salvo).expect("lê de volta");
        t.aceitar_perfil("CNC de volta").expect("importa");
        let mut esperado = marcado.clone();
        esperado.situacao_do_teste = None;
        esperado.identificacao.nome = "CNC de volta".to_owned();
        esperado.versao_formato = esperado.versao_necessaria();
        assert_eq!(t.perfil(), &esperado);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn salvar_poe_a_extensao_e_nao_passa_por_cima_sem_perguntar() {
        let raiz = pasta_temp("extensao");
        let t = tela(&raiz);
        let para = t.perfil_para_salvar().expect("texto");
        let salvo = para.gravar(&raiz.join("central")).expect("grava");
        assert_eq!(salvo, raiz.join("central.axperfil"));
        let antes = std::fs::read(&salvo).expect("lê");
        let erro = para
            .gravar(&raiz.join("central"))
            .expect_err("não passa por cima");
        assert!(erro.contains("já existe"), "{erro}");
        assert_eq!(std::fs::read(&salvo).expect("lê"), antes);
        // Com a extensão escrita inteira, o sistema já perguntou: grava.
        let escrito = para
            .gravar(&raiz.join("central.axperfil"))
            .expect("grava com a extensão");
        assert_eq!(escrito, salvo);
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
