//! Medição de arquivos para o relatório: lê cada arquivo como cena do importador e guarda os números.
//!
//! Usada pelos testes de fixtures da OpenSKP (nomes públicos) e de arquivos reais (`LEITOR_SKP_REAIS`,
//! nomes anônimos e só categorias de erro: nada do conteúdo do arquivo sai daqui).

use std::path::Path;
use std::time::{Duration, Instant};

use leitor_skp::{Erro, Opcoes, leituras_em_andamento};

/// Quanto esperar, entre um arquivo e o próximo, pelas threads de leituras abandonadas. Passado
/// isso, a leitura segue (e pode dar `Ocupado`, que aparece na tabela).
const ESPERA_ENTRE_ARQUIVOS: Duration = Duration::from_secs(60);

/// Categoria de um resultado, em uma palavra para a tabela.
pub fn categoria(erro: &Erro) -> &'static str {
    match erro {
        Erro::NaoAbriu { .. } | Erro::NaoEArquivo | Erro::ArquivoMudou => "disco",
        Erro::Ocupado => "ocupado",
        Erro::ArquivoGrande { .. } => "arquivo grande",
        Erro::ArquivoInvalido { .. } => "inválido",
        Erro::EstruturaRecusada { .. } => "estrutura recusada",
        Erro::TempoEsgotado { .. } => "tempo esgotado",
        Erro::Cancelado => "cancelado",
        Erro::LimiteExcedido { .. } => "limite de saída",
        Erro::LimiteDuranteLeitura { .. } => "limite na leitura",
        Erro::FalhaInterna { .. } => "falha interna (panic)",
        Erro::Conversao { .. } => "conversão",
        Erro::Importador(_) => "importador",
    }
}

/// Espera as threads de leituras anteriores terminarem (ou o prazo de [`ESPERA_ENTRE_ARQUIVOS`]).
/// Assim uma leitura abandonada não soma memória com a seguinte.
pub fn esperar_leituras_terminarem() {
    let prazo = Instant::now() + ESPERA_ENTRE_ARQUIVOS;
    while leituras_em_andamento() > 0 && Instant::now() < prazo {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Uma linha do relatório.
#[derive(Debug, Clone)]
pub struct Linha {
    /// Nome mostrado (público nos fixtures; `real-NNN` nos arquivos reais).
    pub nome: String,
    pub tamanho: u64,
    /// `Ok` ou a categoria do erro.
    pub resultado: String,
    /// Versão do formato, quando o arquivo chegou a ser lido.
    pub versao: String,
    pub tempo_leitura: Option<Duration>,
    pub tempo_conversao: Option<Duration>,
    pub definicoes: usize,
    pub instancias: usize,
    pub triangulos: u64,
    pub triangulos_verso: u64,
    pub triangulos_expandidos: u64,
    pub primitivas_texturizadas: usize,
    pub texturas: usize,
    pub bytes_texturas: u64,
    pub avisos: usize,
    pub triangulos_importador: u64,
    pub triangulos_importador_com_uv: u64,
    pub chapas: usize,
    pub chapas_com_veio: usize,
    /// O que a conversão direta põe nos extras e na cena (só quando a leitura deu `Ok`).
    pub skp: ContagemSkp,
}

/// Contagens da cena do importador que a conversão direta preenche (nós, ocultos, etiquetas,
/// atributos, veio não confiável, verso nos extras e chapas).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContagemSkp {
    pub nos: usize,
    pub nos_com_malha: usize,
    pub malhas: usize,
    pub ocultos: usize,
    pub etiquetas_ocultas: usize,
    pub com_atributos: usize,
    pub malhas_veio_nao_confiavel: usize,
    pub triangulos_verso: u64,
    pub chapas: usize,
    pub chapas_com_veio: usize,
}

/// Conta, na cena do importador, o que a conversão direta guarda em `extras.skp`.
pub fn contagens_skp(cena: &importador::Cena) -> ContagemSkp {
    let mut c = ContagemSkp {
        nos: cena.nos.len(),
        malhas: cena.malhas.len(),
        ..ContagemSkp::default()
    };
    for no in &cena.nos {
        if no.malha.is_some() {
            c.nos_com_malha += 1;
        }
        if let Some(extras) = no.extras.as_ref().map(|e| &e["skp"]) {
            c.ocultos += usize::from(extras["oculto"] == true);
            c.etiquetas_ocultas += usize::from(extras["etiqueta_oculta"] == true);
            if extras["atributos_dinamicos"]
                .as_object()
                .is_some_and(|m| !m.is_empty())
            {
                c.com_atributos += 1;
            }
        }
        let candidatas = no.candidata.iter().chain(
            no.corpos
                .iter()
                .filter_map(|corpo| corpo.candidata.as_ref()),
        );
        for candidata in candidatas {
            c.chapas += 1;
            c.chapas_com_veio += usize::from(candidata.veio.is_some());
        }
    }
    for malha in &cena.malhas {
        if let Some(extras) = malha.extras.as_ref().map(|e| &e["skp"]) {
            if extras["veio_nao_confiavel"] == true {
                c.malhas_veio_nao_confiavel += 1;
            }
            if let Some(verso) = extras["verso"].as_array() {
                c.triangulos_verso += verso
                    .iter()
                    .filter_map(|v| v["triangulos"].as_u64())
                    .sum::<u64>();
            }
        }
    }
    c
}

impl Linha {
    fn vazia(nome: String, tamanho: u64, resultado: String) -> Self {
        Self {
            nome,
            tamanho,
            resultado,
            versao: String::new(),
            tempo_leitura: None,
            tempo_conversao: None,
            definicoes: 0,
            instancias: 0,
            triangulos: 0,
            triangulos_verso: 0,
            triangulos_expandidos: 0,
            primitivas_texturizadas: 0,
            texturas: 0,
            bytes_texturas: 0,
            avisos: 0,
            triangulos_importador: 0,
            triangulos_importador_com_uv: 0,
            chapas: 0,
            chapas_com_veio: 0,
            skp: ContagemSkp::default(),
        }
    }
}

/// Mede um arquivo: `ler_arquivo_como_cena`. Se só a **conversão** falhou (direta ou montagem), lê de
/// novo com `ler_arquivo` para mostrar os números da OpenSKP mesmo assim. Nos outros erros não relê:
/// uma segunda leitura de um arquivo que estourou o tempo ou a memória só gastaria mais.
pub fn medir(caminho: &Path, nome: String, opcoes: &Opcoes) -> Linha {
    let tamanho = std::fs::metadata(caminho).map(|m| m.len()).unwrap_or(0);
    esperar_leituras_terminarem();
    match leitor_skp::ler_arquivo_como_cena(caminho, opcoes) {
        Ok(saida) => {
            let mut linha = Linha::vazia(nome, tamanho, "Ok".into());
            preencher(&mut linha, &saida.leitura.relatorio);
            linha.chapas = saida.leitura.relatorio.chapas_candidatas;
            linha.chapas_com_veio = saida.leitura.relatorio.chapas_com_veio;
            linha.skp = contagens_skp(&saida.cena);
            linha
        }
        Err(erro) => {
            let mut linha = Linha::vazia(nome, tamanho, categoria(&erro).into());
            if matches!(erro, Erro::Conversao { .. } | Erro::Importador(_)) {
                esperar_leituras_terminarem();
                if let Ok(leitura) = leitor_skp::ler_arquivo(caminho, opcoes) {
                    preencher(&mut linha, &leitura.relatorio);
                }
            }
            linha
        }
    }
}

fn preencher(linha: &mut Linha, r: &leitor_skp::Relatorio) {
    linha.versao = r.versao.clone();
    linha.tempo_leitura = Some(r.tempo_leitura);
    linha.tempo_conversao = r.tempo_conversao;
    linha.definicoes = r.definicoes;
    linha.instancias = r.instancias;
    linha.triangulos = r.triangulos;
    linha.triangulos_verso = r.triangulos_verso;
    linha.triangulos_expandidos = r.triangulos_expandidos;
    linha.primitivas_texturizadas = r.primitivas_texturizadas;
    linha.texturas = r.texturas;
    linha.bytes_texturas = r.bytes_texturas;
    linha.avisos = r.avisos.len() + r.avisos_omitidos;
    linha.triangulos_importador = r.triangulos_importador;
    linha.triangulos_importador_com_uv = r.triangulos_importador_com_uv;
}

/// Tabela em Markdown, com um total no fim.
pub fn markdown(titulo: &str, linhas: &[Linha]) -> String {
    let mut s = String::new();
    s.push_str(&format!("# {titulo}\n\n"));
    s.push_str(&format!(
        "Arquivos: {}. Medição real feita pelo teste de `crates/leitor_skp`.\n\n",
        linhas.len()
    ));
    s.push_str("| arquivo | KB | resultado | versão | leitura ms | conversão ms | definições | instâncias | triângulos (verso) | texturas (bytes) | tri. importador (com UV) | chapas (com veio) | avisos |\n");
    s.push_str("|---|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    for l in linhas {
        let ms = |d: Option<Duration>| {
            d.map_or("-".to_string(), |d| {
                format!("{:.1}", d.as_secs_f64() * 1000.0)
            })
        };
        s.push_str(&format!(
            "| {} | {:.1} | {} | {} | {} | {} | {} | {} | {} ({}) | {} ({}) | {} ({}) | {} ({}) | {} |\n",
            l.nome,
            l.tamanho as f64 / 1024.0,
            l.resultado,
            if l.versao.is_empty() { "-" } else { &l.versao },
            ms(l.tempo_leitura),
            ms(l.tempo_conversao),
            l.definicoes,
            l.instancias,
            l.triangulos,
            l.triangulos_verso,
            l.texturas,
            l.bytes_texturas,
            l.triangulos_importador,
            l.triangulos_importador_com_uv,
            l.chapas,
            l.chapas_com_veio,
            l.avisos,
        ));
    }
    let ok = linhas.iter().filter(|l| l.resultado == "Ok").count();
    let com_veio: usize = linhas.iter().map(|l| l.chapas_com_veio).sum();
    let chapas: usize = linhas.iter().map(|l| l.chapas).sum();
    let com_uv = linhas
        .iter()
        .filter(|l| l.triangulos_importador_com_uv > 0)
        .count();
    let texturizados = linhas
        .iter()
        .filter(|l| l.primitivas_texturizadas > 0)
        .count();
    s.push_str(&format!(
        "\nTotal: {ok} de {} lidos como cena; {texturizados} com primitiva texturizada; {com_uv} com triângulos com UV no importador; {chapas} chapas candidatas, {com_veio} com veio.\n",
        linhas.len()
    ));
    s.push_str(&markdown_skp(linhas));
    s
}

/// Tabela da conversão direta: o que a cena guarda em `extras.skp` (só contagens).
pub fn markdown_skp(linhas: &[Linha]) -> String {
    let mut s = String::from(
        "\n## Conversão direta: extras e cena\n\n| arquivo | nós | nós com malha | malhas | ocultos | etiquetas ocultas | com atributos | malhas sem veio | triângulos de verso | chapas | com veio |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n",
    );
    for l in linhas.iter().filter(|l| l.resultado == "Ok") {
        let k = &l.skp;
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            l.nome,
            k.nos,
            k.nos_com_malha,
            k.malhas,
            k.ocultos,
            k.etiquetas_ocultas,
            k.com_atributos,
            k.malhas_veio_nao_confiavel,
            k.triangulos_verso,
            k.chapas,
            k.chapas_com_veio,
        ));
    }
    s
}

/// Escreve o relatório no caminho dado (se houver), criando a pasta se faltar.
pub fn gravar(caminho: &Path, texto: &str) {
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta).expect("criar a pasta do relatório");
    }
    std::fs::write(caminho, texto).expect("gravar o relatório");
}
