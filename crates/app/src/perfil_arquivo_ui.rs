//! O perfil em arquivo (`.axperfil`) na tela "Exportar para fabricação": abrir um arquivo de perfil, dar
//! nome, aceitar (cria um perfil novo da empresa) e salvar o perfil escolhido num arquivo.
//!
//! As contas moram no pacote (`fabricacao::arquivo_de_perfil` lê, confere e escreve o arquivo). Aqui: os
//! textos, os nomes, a gravação e o que muda na [`TelaDeExportacao`]. Nada é gravado antes do "Importar", e
//! o arquivo que o programa recusaria ele mesmo não é salvo: o texto é conferido antes de escolher o lugar.

use std::path::{Path, PathBuf};

use fabricacao::arquivo_de_perfil::{NOME_MAXIMO, problema_do_nome};
use fabricacao::maquina::{TipoFerramenta, ZeroZ};
use fabricacao::perfil::{
    CampoColuna, Coluna, ConfigMedidas, DescontoFita, FitaComo, MedidaEnviada, Perfil,
    PrimeiroLado, SeparadorColunas, SeparadorDecimal, SobraEm,
};
use fabricacao::sanear_nome;
use fabricacao::verificacao::Saidas;
use fabricacao::{
    ErroDoArquivoDePerfil, PerfilDoArquivo, arquivo_do_perfil, ler_arquivo_de_perfil,
};
use slint::ComponentHandle;

use crate::arquivo_ui::Ctx;
use crate::exportacao_ui::{
    Compartilhada, ProjetoDaPrevia, TelaDeExportacao, agir, carregar_edicao, descrever_saidas,
    limpar_teste, plural, rotulo_do_sistema, texto_de_mm, texto_do_erro_do_catalogo,
    texto_do_problema,
};
use crate::maquina_ui::{
    caminho_de_teste, com_a_extensao, com_dialogo, ler_limitado, linha_da_ferramenta,
    linha_da_maquina,
};
use crate::tabelas_disco::gravar_atomico;
use crate::{Exportacao, Janela, ResumoDoPerfil};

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

/// Como o programa diz por que não salvou em arquivo: o primeiro problema e a conta dos outros. A linha de
/// mensagem tem pouco espaço; a lista inteira fica no resumo de importação, que tem a tela toda.
fn motivo_de_salvar(e: &ErroDoArquivoDePerfil) -> String {
    match e {
        ErroDoArquivoDePerfil::Problemas { primeiros, outros } => {
            let Some(primeiro) = primeiros.first() else {
                return e.to_string();
            };
            // Os outros são os que vêm depois do primeiro na lista e os que ficaram de fora dela.
            let mais = (primeiros.len() - 1).saturating_add(*outros);
            if mais > 0 {
                format!("{} (e mais {mais})", texto_do_problema(primeiro))
            } else {
                texto_do_problema(primeiro)
            }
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
        // As mesmas conferências do nome do arquivo: um caractere invisível ou um espaço estranho faz outro
        // nome que parece igual ao de fábrica.
        if let Some(problema) = problema_do_nome(nome) {
            return (false, format!("O nome {problema}."));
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
            texto: arquivo_do_perfil(perfil).map_err(|e| motivo_de_salvar(&e))?,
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

/// Até quantos campos desconhecidos e quantos avisos do autoteste o resumo escreve; o resto vira "e mais n".
const ITENS_NO_RESUMO: usize = 10;
/// Quantos caracteres de um texto suspeito o aviso mostra.
const TRECHO_NO_AVISO: usize = 40;
/// Altura segura abaixo disto (mm) é pouco para o movimento rápido: quase sempre é centímetro.
const ALTURA_SEGURA_MINIMA_MM: f64 = 5.0;

/// O resumo que a pessoa lê antes de aceitar o arquivo de perfil: o que o perfil faz, para ela comparar
/// com o que a central espera.
fn resumo_do_perfil(a: &PerfilDoArquivo) -> ResumoDoPerfil {
    let p = &a.perfil;
    let s = &p.identificacao.saidas;
    let saidas = descrever_saidas(Saidas {
        lista: s.lista,
        orcamento: s.orcamento,
        etiquetas: s.etiquetas,
        // `SaidasLigadas` não tem a furação na etiqueta: o resumo não a mostra.
        furacao_na_etiqueta: false,
        dxf: s.dxf,
        plano: s.plano,
        chapas: s.chapas,
        gcode: s.gcode,
    });
    let conferir = p
        .conferir_no_destino
        .iter()
        .map(|ponto| format!("• {ponto}"))
        .collect::<Vec<_>>()
        .join("\n");
    ResumoDoPerfil {
        erro: "".into(),
        alertas: alertas_do_perfil(a).join("\n").into(),
        saidas: saidas.into(),
        lista: itens_da_lista(p).join("\n").into(),
        colunas: texto_das_colunas(p).into(),
        maquina: texto_da_maquina(p).into(),
        conferir: conferir.into(),
    }
}

/// Uma linha por coisa que a lista faz. Com a lista desligada, a linha que diz isso vem primeiro, e saem só
/// a sobra e o desconto da fita, quando valem: eles mudam a medida de corte de toda peça, que o plano de corte
/// e as etiquetas usam. O resto descreveria um arquivo que não sai.
fn itens_da_lista(p: &Perfil) -> Vec<String> {
    let (lista, medidas) = (&p.lista, &p.medidas);
    if !p.identificacao.saidas.lista {
        let mut itens = vec!["A lista está desligada neste perfil.".to_owned()];
        itens.extend(sobra_e_desconto(medidas));
        return itens;
    }
    let mut itens = vec![match medidas.medida_enviada {
        MedidaEnviada::Corte => "Medida de corte, já sem a fita.".to_owned(),
        MedidaEnviada::Final => "Medida final, com a fita.".to_owned(),
    }];
    itens.extend(sobra_e_desconto(medidas));
    let decimal = match medidas.separador_decimal {
        SeparadorDecimal::Virgula => "vírgula",
        SeparadorDecimal::Ponto => "ponto",
    };
    let mut separacao = format!(
        "Separador: {}. Decimal: {decimal}. Casas: {}.",
        texto_do_separador(lista.separador),
        medidas.casas_decimais
    );
    if medidas.escrever_unidade {
        separacao.push_str(" Com \"mm\" depois do número.");
    }
    itens.push(separacao);
    let mut titulos = String::from(if lista.cabecalho {
        "Com linha de títulos."
    } else {
        "Sem linha de títulos."
    });
    titulos.push_str(if lista.agrupar_iguais {
        " Peças iguais juntas numa linha."
    } else {
        " Uma linha para cada peça."
    });
    titulos.push_str(if lista.incluir_ferragens {
        " Com as ferragens."
    } else {
        " Sem as ferragens."
    });
    itens.push(titulos);
    if matches!(lista.primeiro_lado, PrimeiroLado::SentidoDoVeio) {
        itens.push("A peça com veio na largura sai girada na lista.".to_owned());
    }
    itens.push(format!(
        "Sistema dos códigos: {}.",
        rotulo_do_sistema(&p.identificacao.sistema_codigo_externo)
    ));
    let colunas = &lista.colunas;
    if tem_coluna(
        colunas,
        &[
            CampoColuna::BordaYmin,
            CampoColuna::BordaYmax,
            CampoColuna::BordaXmin,
            CampoColuna::BordaXmax,
            CampoColuna::BordaInclinada,
            CampoColuna::FitaDaBordaInclinada,
        ],
    ) {
        itens.push(match lista.fita_como {
            FitaComo::Nome => "Fita: pelo nome.".to_owned(),
            FitaComo::Codigo => "Fita: pelo código do sistema.".to_owned(),
            FitaComo::Simbolo => format!(
                "Fita: com o símbolo {}.",
                entre_aspas(&lista.textos.simbolo_fita)
            ),
        });
    }
    if tem_coluna(colunas, &[CampoColuna::PodeGirar]) {
        itens.push(format!(
            "Pode girar: {}. Não pode girar: {}.",
            entre_aspas(&lista.textos.pode_girar),
            entre_aspas(&lista.textos.nao_pode_girar)
        ));
    }
    if tem_coluna(colunas, &[CampoColuna::Veio]) {
        itens.push(format!(
            "Veio no comprimento: {}. Na largura: {}. Sem veio: {}.",
            entre_aspas(&lista.textos.veio_comprimento),
            entre_aspas(&lista.textos.veio_largura),
            entre_aspas(&lista.textos.veio_indiferente)
        ));
    }
    if tem_coluna(colunas, &[CampoColuna::ChapaTemVeio]) {
        itens.push(format!(
            "Chapa com veio: {}. Sem veio: {}.",
            entre_aspas(&lista.textos.chapa_com_veio),
            entre_aspas(&lista.textos.chapa_sem_veio)
        ));
    }
    itens
}

/// A sobra para esquadrejar e o desconto da fita, quando valem. Saem com a lista ligada ou não.
fn sobra_e_desconto(medidas: &ConfigMedidas) -> Vec<String> {
    let mut itens = Vec::new();
    if medidas.sobra_esquadrejar.um() > 0 {
        let mm = texto_de_mm(medidas.sobra_esquadrejar);
        itens.push(match medidas.sobra_em {
            SobraEm::Sempre => format!("Soma {mm} mm de sobra a cada medida de corte."),
            SobraEm::SoBordasComFita => {
                format!("Soma {mm} mm de sobra à medida de corte, só na dimensão com fita.")
            }
        });
    }
    if let DescontoFita::DescontaAPartirDe(limite) = medidas.desconto_fita {
        itens.push(format!(
            "Desconta a fita de {} mm para cima, e não pelo padrão do móvel.",
            texto_de_mm(limite)
        ));
    }
    itens
}

/// Uma coluna por linha: posição, título e o dado que ela leva. A de texto fixo mostra o texto.
fn texto_das_colunas(p: &Perfil) -> String {
    p.lista
        .colunas
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let n = i + 1;
            if matches!(c.campo, CampoColuna::TextoFixo) {
                format!(
                    "{n}. {}: texto fixo \"{}\"",
                    c.titulo,
                    c.texto.as_deref().unwrap_or("")
                )
            } else {
                format!("{n}. {}: {}", c.titulo, c.campo.rotulo())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A máquina do perfil, para a pessoa comparar com a dela: o cadastro e a ficha.
fn texto_da_maquina(p: &Perfil) -> String {
    let Some(m) = &p.maquina else {
        return "Este perfil não tem máquina CNC.".to_owned();
    };
    let (selo, linha) = linha_da_maquina(p);
    let ficha = p.ficha_da_maquina.as_ref();
    let mut linhas = vec![format!("{selo}. {linha}")];
    for (rotulo, valor) in [
        ("Fabricante", ficha.and_then(|f| f.fabricante.as_deref())),
        ("Modelo", ficha.and_then(|f| f.modelo.as_deref())),
        ("Comando", ficha.and_then(|f| f.comando.as_deref())),
    ] {
        linhas.push(format!("{rotulo}: {}", valor.unwrap_or("não informado")));
    }
    linhas.push(format!(
        "Altura segura: {} mm acima da chapa.",
        texto_de_mm(m.mesa.altura_segura)
    ));
    if let Some(gcode) = &m.gcode {
        linhas.push(format!(
            "Altura de troca: {} mm acima da chapa.",
            texto_de_mm(gcode.altura_de_troca)
        ));
    }
    linhas.push(match m.mesa.zero_z {
        ZeroZ::TopoDaChapa => "Zero do Z: no topo da chapa.".to_owned(),
        ZeroZ::MesaDeSacrificio => "Zero do Z: na mesa de sacrifício.".to_owned(),
    });
    linhas.push(format!(
        "Entrada na mesa: até {} mm.",
        texto_de_mm(m.mesa.entrada_maxima_na_mesa)
    ));
    for f in &m.ferramentas {
        let l = linha_da_ferramenta(f);
        // Na fresa, a velocidade é a de corte: a de entrada sai à parte. Na broca, a velocidade já é a de entrada.
        let entrada = match f.tipo {
            TipoFerramenta::Fresa => format!(" · entrada {} mm/min", f.avanco_de_entrada),
            TipoFerramenta::Broca => String::new(),
        };
        linhas.push(format!(
            "{} · {} · {} · {} · {}{entrada} · até {} mm por passada",
            l.posicao,
            l.nome,
            l.tipo,
            l.usos,
            l.velocidade,
            texto_de_mm(f.profundidade_por_passada)
        ));
    }
    if let Some(obs) = ficha.and_then(|f| f.observacoes.as_deref()) {
        linhas.push(format!("Observações: {obs}"));
    }
    linhas.join("\n")
}

/// Os avisos do resumo, na ordem: marca, campos que este programa não conhece, máquina, altura segura,
/// troca, autoteste e a fórmula que o Excel leria.
fn alertas_do_perfil(a: &PerfilDoArquivo) -> Vec<String> {
    let p = &a.perfil;
    let mut alertas = Vec::new();
    if a.tinha_marca {
        alertas.push(
            "O arquivo traz uma marca de teste no destino. Ela é de quem o gerou e não entra: depois do seu teste, marque aqui."
                .to_owned(),
        );
    }
    if !a.campos_ignorados.is_empty() {
        let mut nomes = a
            .campos_ignorados
            .iter()
            .take(ITENS_NO_RESUMO)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let mais = a.campos_ignorados.len().saturating_sub(ITENS_NO_RESUMO);
        if mais > 0 {
            nomes.push_str(&format!(" e mais {mais}"));
        }
        alertas.push(format!(
            "O arquivo traz campos que este programa não conhece, e eles não valem aqui: {nomes}."
        ));
    }
    if let Some(m) = &p.maquina {
        alertas.push(if m.de_exemplo {
            "Máquina de exemplo: as velocidades e alturas são inventadas. Ela mostra como fica e não grava G-code."
                .to_owned()
        } else {
            "Este perfil traz uma máquina CNC. As medidas, as ferramentas e as alturas são da máquina de quem gerou o arquivo: se a sua for outra, não use o G-code dele."
                .to_owned()
        });
        if m.mesa.altura_segura.mm() < ALTURA_SEGURA_MINIMA_MM {
            alertas.push(format!(
                "Altura segura de {} mm: é pouco para o movimento rápido. Confira se o arquivo não está em centímetros.",
                texto_de_mm(m.mesa.altura_segura)
            ));
        }
        if !m.troca_automatica {
            alertas.push(
                "Máquina sem troca automática: a chapa que usa mais de uma ferramenta ainda não sai em G-code (PF004)."
                    .to_owned(),
            );
        }
    }
    for aviso in a.avisos_da_maquina.iter().take(ITENS_NO_RESUMO) {
        alertas.push(format!("Autoteste da máquina: {aviso}"));
    }
    let mais = a.avisos_da_maquina.len().saturating_sub(ITENS_NO_RESUMO);
    if mais > 0 {
        alertas.push(format!(
            "Autoteste da máquina: e mais {}.",
            plural(mais, "aviso", "avisos")
        ));
    }
    if let Some(trecho) = primeiro_texto_suspeito(p) {
        alertas.push(format!(
            "A lista escreve \"{trecho}\", que o Excel pode ler como fórmula. Se você não reconhece esse texto, não importe."
        ));
    }
    alertas
}

/// O primeiro texto da lista que o Excel leria como fórmula, cortado para mostrar. Só vale com a lista
/// ligada: desligada, nada é escrito. Títulos entram só com `cabecalho` (sem ele, não saem no arquivo).
fn primeiro_texto_suspeito(p: &Perfil) -> Option<String> {
    if !p.identificacao.saidas.lista {
        return None;
    }
    let lista = &p.lista;
    let mut textos: Vec<&str> = Vec::new();
    if lista.cabecalho {
        textos.extend(lista.colunas.iter().map(|c| c.titulo.as_str()));
    }
    textos.extend(
        lista
            .colunas
            .iter()
            .filter(|c| matches!(c.campo, CampoColuna::TextoFixo))
            .filter_map(|c| c.texto.as_deref()),
    );
    let t = &lista.textos;
    textos.extend([
        t.veio_comprimento.as_str(),
        t.veio_largura.as_str(),
        t.veio_indiferente.as_str(),
        t.tipo_chapa.as_str(),
        t.tipo_fita.as_str(),
        t.tipo_outro.as_str(),
        t.tipo_ferragem.as_str(),
        t.simbolo_fita.as_str(),
        t.chapa_com_veio.as_str(),
        t.chapa_sem_veio.as_str(),
        t.pode_girar.as_str(),
        t.nao_pode_girar.as_str(),
    ]);
    textos
        .into_iter()
        .find(|texto| formula_suspeita(texto))
        .map(|texto| {
            let cortado: String = texto.chars().take(TRECHO_NO_AVISO).collect();
            if texto.chars().count() > TRECHO_NO_AVISO {
                format!("{cortado}…")
            } else {
                cortado
            }
        })
}

/// Começa como fórmula (`=`, `+`, `-`, `@`) depois dos espaços do começo. Um `-` sozinho é um "não" comum.
fn formula_suspeita(texto: &str) -> bool {
    let texto = texto.trim_start();
    texto.chars().count() > 1 && texto.starts_with(['=', '+', '-', '@'])
}

/// Um texto entre aspas, ou `vazio` quando não há texto: é como o resumo mostra o que a lista escreve.
fn entre_aspas(texto: &str) -> String {
    if texto.is_empty() {
        "vazio".to_owned()
    } else {
        format!("\"{texto}\"")
    }
}

/// Se alguma das colunas leva um destes dados.
fn tem_coluna(colunas: &[Coluna], campos: &[CampoColuna]) -> bool {
    colunas.iter().any(|c| campos.contains(&c.campo))
}

/// O nome do separador de colunas, como a pessoa o lê.
fn texto_do_separador(separador: SeparadorColunas) -> &'static str {
    match separador {
        SeparadorColunas::PontoEVirgula => "ponto e vírgula",
        SeparadorColunas::Virgula => "vírgula",
        SeparadorColunas::Tabulacao => "tabulação",
    }
}

/// Lê o arquivo e abre a janela com o resumo, ou com o motivo da recusa. O nome que entra é livre desde já.
fn abrir_importacao_de_perfil(app: &Janela, t: &mut TelaDeExportacao, caminho: &Path) {
    let g = app.global::<Exportacao>();
    match t.abrir_perfil(caminho) {
        Ok(arquivo) => {
            let nome_do_arquivo = arquivo.perfil.identificacao.nome.trim().to_owned();
            let resumo = resumo_do_perfil(arquivo);
            let nome = t.nome_livre(&nome_do_arquivo);
            let (vale, situacao) = t.situacao_do_nome(&nome);
            g.set_imp_perfil(resumo);
            g.set_imp_perfil_nome(nome.as_str().into());
            g.set_imp_perfil_vale(vale);
            g.set_imp_perfil_situacao(situacao.into());
        }
        Err(motivo) => {
            g.set_imp_perfil(ResumoDoPerfil {
                erro: motivo.into(),
                ..ResumoDoPerfil::default()
            });
        }
    }
    g.set_importando_perfil(true);
}

/// A situação do nome que a pessoa digita: se entra, e o texto que a tela mostra.
fn mostrar_situacao_do_perfil(app: &Janela, t: &TelaDeExportacao, nome: &str) {
    let g = app.global::<Exportacao>();
    let (vale, situacao) = t.situacao_do_nome(nome);
    g.set_imp_perfil_vale(vale);
    g.set_imp_perfil_situacao(situacao.into());
}

/// Aceita o arquivo como perfil novo com `nome`. Com erro, a janela fica para tentar outro nome.
fn aceitar_importacao_de_perfil(
    app: &Janela,
    t: &mut TelaDeExportacao,
    projeto: ProjetoDaPrevia<'_>,
    nome: &str,
) {
    let g = app.global::<Exportacao>();
    match t.aceitar_perfil(nome) {
        Ok(()) => {
            g.set_importando_perfil(false);
            carregar_edicao(app, t, projeto, None);
            // O perfil em uso passou a ser outro: a marca digitada para o anterior sai do editor.
            limpar_teste(app);
        }
        Err(motivo) => {
            let (vale, _) = t.situacao_do_nome(nome);
            g.set_imp_perfil_vale(vale);
            g.set_imp_perfil_situacao(format!("Não foi importado: {motivo}").into());
        }
    }
}

async fn escolher_perfil() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_PERFIL_ARQUIVO") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Importar perfil")
        .add_filter("Perfil Axiordos", &[EXTENSAO])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

async fn escolher_destino_do_perfil(nome: String) -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_PERFIL_SAIDA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Salvar perfil em arquivo")
        .add_filter("Perfil Axiordos", &[EXTENSAO])
        .set_file_name(format!("{}.{EXTENSAO}", sanear_nome(&nome)))
        .save_file()
        .await
        .map(|a| a.path().to_path_buf())
}

/// O motivo de não salvar em arquivo vai para a linha de mensagem do editor, que só existe com o editor
/// aberto e sem problema da edição (quem tem problema já o vê, na linha `ed-problema`). Fora disso, vai para
/// o resultado, que aparece sempre.
fn mostrar_erro_de_salvar(app: &Janela, t: &mut TelaDeExportacao, motivo: &str) {
    let g = app.global::<Exportacao>();
    let texto = format!("O perfil não foi salvo em arquivo: {motivo}.");
    if g.get_editando() && g.get_ed_problema().is_empty() {
        t.resultado.clear();
        g.set_ed_mensagem(texto.into());
        g.set_ed_erro(true);
    } else {
        t.resultado = texto;
        g.set_ed_mensagem("".into());
    }
}

/// Salvo em arquivo: o texto vai para o resultado, e a linha de mensagem do editor fica vazia.
fn mostrar_resultado_de_salvar(app: &Janela, t: &mut TelaDeExportacao, texto: String) {
    t.resultado = texto;
    app.global::<Exportacao>().set_ed_mensagem("".into());
}

/// Liga os callbacks do perfil em arquivo (a tela fica em `ui/exportacao.slint`). Roda logo antes da
/// máquina, que cuida da máquina avulsa.
pub fn ligar(ctx: &Ctx, tela: &Compartilhada) {
    let Some(app) = ctx.app.upgrade() else { return };
    let g = app.global::<Exportacao>();
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_perfil(move || {
            let tela = tela.clone();
            com_dialogo(&ctx, escolher_perfil(), move |ctx, caminho| {
                agir(ctx, &tela, |app, t, _| {
                    abrir_importacao_de_perfil(app, t, &caminho)
                });
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_perfil_nome_mudou(move |nome| {
            agir(&ctx, &tela, |app, t, _| {
                mostrar_situacao_do_perfil(app, t, &nome)
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_perfil_aceitar(move |nome| {
            agir(&ctx, &tela, |app, t, e| {
                aceitar_importacao_de_perfil(app, t, ProjetoDaPrevia::do_estado(e), &nome);
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_perfil_cancelar(move || {
            agir(&ctx, &tela, |app, t, _| {
                t.importacao_de_perfil = None;
                app.global::<Exportacao>().set_importando_perfil(false);
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_salvar_perfil_em_arquivo(move || {
            // O nome e o conteúdo saem do mesmo perfil, antes do diálogo.
            let mut pronto = None;
            agir(&ctx, &tela, |app, t, _| match t.perfil_para_salvar() {
                Ok(p) => pronto = Some(p),
                Err(motivo) => mostrar_erro_de_salvar(app, t, &motivo),
            });
            let Some(perfil) = pronto else { return };
            let tela = tela.clone();
            let escolha = escolher_destino_do_perfil(perfil.nome.clone());
            com_dialogo(&ctx, escolha, move |ctx, c| {
                agir(ctx, &tela, |app, t, _| match perfil.gravar(&c) {
                    Ok(onde) => mostrar_resultado_de_salvar(app, t, perfil.resultado(&onde)),
                    Err(motivo) => mostrar_erro_de_salvar(app, t, &motivo),
                });
            });
        });
    }
    if cfg!(debug_assertions) {
        preparar_captura(ctx, tela);
    }
}

/// Só nas compilações de teste, para as capturas sob Xvfb: `AXIORDOS_TESTE_EXPORTACAO=importar-perfil`
/// abre o resumo do arquivo de `AXIORDOS_TESTE_PERFIL_ARQUIVO`. Os outros modos são os da `maquina_ui`.
fn preparar_captura(ctx: &Ctx, tela: &Compartilhada) {
    if std::env::var("AXIORDOS_TESTE_EXPORTACAO").as_deref() != Ok("importar-perfil") {
        return;
    }
    let Some(caminho) = caminho_de_teste("AXIORDOS_TESTE_PERFIL_ARQUIVO") else {
        return;
    };
    agir(ctx, tela, |app, t, _| {
        abrir_importacao_de_perfil(app, t, &caminho)
    });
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
    fn nome_com_caractere_que_nao_se_ve_nao_vale() {
        let t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let (livre, texto) = t.situacao_do_nome("Cortecloud\u{200B}");
        assert!(!livre);
        assert_eq!(texto, "O nome tem caractere invisível.");
        let (livre, texto) = t.situacao_do_nome("CNC\u{00A0}de exemplo");
        assert!(!livre);
        assert_eq!(texto, "O nome tem espaço repetido ou que não é o comum.");
        assert!(!t.situacao_do_nome("CNC  de exemplo").0);
        let (livre, texto) = t.situacao_do_nome("Padra\u{0303}o");
        assert!(!livre);
        assert_eq!(
            texto,
            "O nome tem acento separado da letra: escreva o nome de novo."
        );
        assert!(t.situacao_do_nome("Padrão").0);
    }

    #[test]
    fn aceitar_recusa_o_nome_que_nao_vale() {
        let pasta = pasta_temp("nome-que-nao-vale");
        let mut t = tela(&pasta);
        let caminho = arquivo_do_perfil_de_teste(&pasta, "Central Norte", |_| {});
        t.abrir_perfil(&caminho).expect("abre o arquivo");
        let antes = conteudo_da_pasta(&pasta);
        let erro = t
            .aceitar_perfil("Cortecloud\u{200B}")
            .expect_err("o nome não vale");
        assert_eq!(erro, "O nome tem caractere invisível.");
        assert_eq!(conteudo_da_pasta(&pasta), antes);
        assert!(t.importacao_de_perfil.is_some());
        let _ = std::fs::remove_dir_all(&pasta);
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

    /// Um perfil como chegou do arquivo: sem marca, sem campos a mais e sem avisos do autoteste.
    fn chegado(perfil: Perfil) -> PerfilDoArquivo {
        PerfilDoArquivo {
            perfil,
            tinha_marca: false,
            avisos_da_maquina: Vec::new(),
            campos_ignorados: Vec::new(),
        }
    }

    /// O "CNC de exemplo" de fábrica (índice 3), com máquina e ficha.
    fn cnc_de_exemplo() -> Perfil {
        perfis_de_fabrica()[3].clone()
    }

    #[test]
    fn resumo_diz_o_que_o_perfil_faz() {
        let r = resumo_do_perfil(&chegado(perfis_de_fabrica()[4].clone()));
        assert_eq!(r.erro.as_str(), "");
        assert_eq!(r.alertas.as_str(), "");
        assert_eq!(r.maquina.as_str(), "Este perfil não tem máquina CNC.");
        assert_eq!(r.conferir.as_str().matches("• ").count(), 7);
        assert_eq!(
            r.lista.as_str(),
            "Medida final, com a fita.\nSeparador: tabulação. Decimal: vírgula. Casas: 0.\nSem linha de títulos. Peças iguais juntas numa linha. Sem as ferragens.\nA peça com veio na largura sai girada na lista.\nSistema dos códigos: Nome do catálogo (sem código).\nFita: pelo nome.\nPode girar: \"S\". Não pode girar: vazio."
        );
        let colunas: Vec<&str> = r.colunas.as_str().lines().collect();
        assert_eq!(colunas.len(), 11);
        assert_eq!(colunas[0], "1. Quantidade: Quantidade");
        assert_eq!(colunas[3], "4. Função: Nome da peça");
        assert_eq!(colunas[9], "10. Complemento: Número da peça");
        assert_eq!(colunas[10], "11. Girar: Pode girar");

        // "Girar" com "N" e "não gira" com "S": a última linha mostra os dois.
        let mut trocado = perfis_de_fabrica()[4].clone();
        trocado.lista.textos.pode_girar = "N".to_owned();
        trocado.lista.textos.nao_pode_girar = "S".to_owned();
        let r = resumo_do_perfil(&chegado(trocado));
        assert_eq!(
            r.lista.as_str().lines().last(),
            Some("Pode girar: \"N\". Não pode girar: \"S\".")
        );
    }

    #[test]
    fn resumo_mostra_sobra_desconto_unidade_e_texto_fixo() {
        let mut p = perfis_de_fabrica()[0].clone();
        p.medidas.medida_enviada = MedidaEnviada::Corte;
        p.medidas.sobra_esquadrejar = Medida::de_um(10_000);
        p.medidas.sobra_em = SobraEm::SoBordasComFita;
        p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(Medida::de_decimos(4));
        p.medidas.separador_decimal = SeparadorDecimal::Ponto;
        p.medidas.casas_decimais = 1;
        p.medidas.escrever_unidade = true;
        p.lista.separador = SeparadorColunas::PontoEVirgula;
        p.lista.cabecalho = true;
        p.lista.agrupar_iguais = false;
        p.lista.incluir_ferragens = true;
        p.lista.primeiro_lado = PrimeiroLado::Comprimento;
        p.identificacao.sistema_codigo_externo = None;
        p.lista.colunas = vec![
            Coluna {
                campo: CampoColuna::Nome,
                titulo: "Peça".to_owned(),
                texto: None,
            },
            Coluna {
                campo: CampoColuna::TextoFixo,
                titulo: "Obs".to_owned(),
                texto: Some("X-1".to_owned()),
            },
        ];
        let r = resumo_do_perfil(&chegado(p.clone()));
        assert_eq!(
            r.lista.as_str(),
            "Medida de corte, já sem a fita.\nSoma 10 mm de sobra à medida de corte, só na dimensão com fita.\nDesconta a fita de 0,4 mm para cima, e não pelo padrão do móvel.\nSeparador: ponto e vírgula. Decimal: ponto. Casas: 1. Com \"mm\" depois do número.\nCom linha de títulos. Uma linha para cada peça. Com as ferragens.\nSistema dos códigos: Nome do catálogo (sem código)."
        );
        assert_eq!(
            r.colunas.as_str(),
            "1. Peça: Nome da peça\n2. Obs: texto fixo \"X-1\""
        );
        // Com a lista desligada, a linha que diz isso, e a sobra e o desconto que mudam a medida de corte.
        p.identificacao.saidas.lista = false;
        assert_eq!(
            resumo_do_perfil(&chegado(p.clone())).lista.as_str(),
            "A lista está desligada neste perfil.\nSoma 10 mm de sobra à medida de corte, só na dimensão com fita.\nDesconta a fita de 0,4 mm para cima, e não pelo padrão do móvel."
        );
        // Sem sobra nem desconto, com a lista desligada: só a primeira linha.
        p.medidas.sobra_esquadrejar = Medida::de_um(0);
        p.medidas.desconto_fita = DescontoFita::UsarPadraoEmpresa;
        assert_eq!(
            resumo_do_perfil(&chegado(p)).lista.as_str(),
            "A lista está desligada neste perfil."
        );
    }

    #[test]
    fn colunas_de_veio_e_de_fita_dizem_o_texto_do_perfil() {
        let mut p = perfis_de_fabrica()[4].clone();
        p.lista.colunas.push(Coluna {
            campo: CampoColuna::Veio,
            titulo: "Veio".to_owned(),
            texto: None,
        });
        p.lista.colunas.push(Coluna {
            campo: CampoColuna::ChapaTemVeio,
            titulo: "Veio chapa".to_owned(),
            texto: None,
        });
        p.lista.fita_como = FitaComo::Simbolo;
        p.lista.textos.simbolo_fita = "F".to_owned();
        let r = resumo_do_perfil(&chegado(p));
        let linhas: Vec<&str> = r.lista.as_str().lines().collect();
        assert!(linhas.contains(&"Fita: com o símbolo \"F\"."), "{linhas:?}");
        assert!(linhas.contains(
            &"Veio no comprimento: \"Comprimento\". Na largura: \"Largura\". Sem veio: vazio."
        ));
        assert!(linhas.contains(&"Chapa com veio: \"S\". Sem veio: \"N\"."));
    }

    #[test]
    fn resumo_da_maquina_do_cnc_de_exemplo() {
        let p = cnc_de_exemplo();
        let obs = p
            .ficha_da_maquina
            .as_ref()
            .and_then(|f| f.observacoes.clone())
            .expect("a ficha tem observações");
        let r = resumo_do_perfil(&chegado(p));
        let esperado = format!(
            "DE EXEMPLO: NÃO GRAVA G-CODE. Máquina de exemplo · Mesa 2850 × 1950 mm · 7 ferramentas · troca automática\n\
Fabricante: não informado\nModelo: não informado\nComando: não informado\n\
Altura segura: 15 mm acima da chapa.\nAltura de troca: 50 mm acima da chapa.\nZero do Z: no topo da chapa.\nEntrada na mesa: até 0,5 mm.\n\
T1 · Fresa 6 de contorno · Fresa 6 mm · contorno · 18000 rpm, 6000 mm/min · entrada 2000 mm/min · até 6 mm por passada\n\
T2 · Fresa 5 de rasgo e furo · Fresa 5 mm · rasgo, rebaixo, furo · 18000 rpm, 6000 mm/min · entrada 2000 mm/min · até 6 mm por passada\n\
T3 · Broca 3 · Broca 3 mm · furo · 4500 rpm, 1500 mm/min · até 30 mm por passada\n\
T4 · Broca 5 · Broca 5 mm · furo · 4500 rpm, 1500 mm/min · até 30 mm por passada\n\
T5 · Broca 8 · Broca 8 mm · furo · 4500 rpm, 1500 mm/min · até 30 mm por passada\n\
T6 · Broca 15 · Broca 15 mm · furo · 4000 rpm, 1000 mm/min · até 30 mm por passada\n\
T7 · Broca 35 de dobradiça · Broca 35 mm · furo · 3000 rpm, 600 mm/min · até 30 mm por passada\n\
Observações: {obs}"
        );
        assert_eq!(r.maquina.as_str(), esperado);
    }

    #[test]
    fn alertas_do_resumo() {
        // 1. A marca de teste.
        let mut a = chegado(perfis_de_fabrica()[4].clone());
        a.tinha_marca = true;
        assert_eq!(
            resumo_do_perfil(&a).alertas.as_str(),
            "O arquivo traz uma marca de teste no destino. Ela é de quem o gerou e não entra: depois do seu teste, marque aqui."
        );

        // Campos que o programa não conhece: 11 dão dez e "e mais 1".
        let mut a = chegado(perfis_de_fabrica()[4].clone());
        a.campos_ignorados = (1..=11).map(|i| format!("campo{i}")).collect();
        assert_eq!(
            resumo_do_perfil(&a).alertas.as_str(),
            "O arquivo traz campos que este programa não conhece, e eles não valem aqui: campo1, campo2, campo3, campo4, campo5, campo6, campo7, campo8, campo9, campo10 e mais 1."
        );

        // 2 e 3: a máquina de exemplo vem antes, e a troca automática depois.
        let mut p = cnc_de_exemplo();
        p.maquina.as_mut().expect("máquina").troca_automatica = false;
        assert_eq!(
            resumo_do_perfil(&chegado(p)).alertas.as_str(),
            "Máquina de exemplo: as velocidades e alturas são inventadas. Ela mostra como fica e não grava G-code.\nMáquina sem troca automática: a chapa que usa mais de uma ferramenta ainda não sai em G-code (PF004)."
        );

        // 2: máquina de outra empresa.
        let mut p = cnc_de_exemplo();
        p.maquina.as_mut().expect("máquina").de_exemplo = false;
        assert_eq!(
            resumo_do_perfil(&chegado(p)).alertas.as_str(),
            "Este perfil traz uma máquina CNC. As medidas, as ferramentas e as alturas são da máquina de quem gerou o arquivo: se a sua for outra, não use o G-code dele."
        );

        // Altura segura: 4,9 mm avisa; 5 mm não.
        let mut p = cnc_de_exemplo();
        p.maquina.as_mut().expect("máquina").mesa.altura_segura = Medida::de_decimos(49);
        let abaixo = resumo_do_perfil(&chegado(p.clone())).alertas;
        assert!(abaixo.as_str().contains(
            "Altura segura de 4,9 mm: é pouco para o movimento rápido. Confira se o arquivo não está em centímetros."
        ));
        p.maquina.as_mut().expect("máquina").mesa.altura_segura = Medida::de_um(5_000);
        let igual = resumo_do_perfil(&chegado(p)).alertas;
        assert!(!igual.as_str().contains("Altura segura de"));

        // Autoteste: dez avisos e a conta dos outros.
        let mut a = chegado(perfis_de_fabrica()[4].clone());
        a.avisos_da_maquina = (1..=12).map(|i| format!("aviso {i}")).collect();
        let alertas = resumo_do_perfil(&a).alertas;
        let linhas: Vec<&str> = alertas.as_str().lines().collect();
        assert_eq!(linhas.len(), 11);
        assert_eq!(linhas[0], "Autoteste da máquina: aviso 1");
        assert_eq!(linhas[9], "Autoteste da máquina: aviso 10");
        assert_eq!(linhas[10], "Autoteste da máquina: e mais 2 avisos.");

        // 5: um texto que o Excel leria como fórmula.
        let mut p = perfis_de_fabrica()[4].clone();
        p.lista.cabecalho = true;
        p.lista.colunas[0].titulo = "=A1+1".to_owned();
        let aviso = "A lista escreve \"=A1+1\", que o Excel pode ler como fórmula. Se você não reconhece esse texto, não importe.";
        assert_eq!(
            resumo_do_perfil(&chegado(p.clone())).alertas.as_str(),
            aviso
        );
        // Sem linha de títulos, o título não sai no arquivo: não avisa.
        p.lista.cabecalho = false;
        assert_eq!(resumo_do_perfil(&chegado(p.clone())).alertas.as_str(), "");
        // Um "-" sozinho é um "não" comum: não avisa.
        p.lista.cabecalho = true;
        p.lista.colunas[0].titulo = "-".to_owned();
        assert_eq!(resumo_do_perfil(&chegado(p.clone())).alertas.as_str(), "");
        // Mais de 40 caracteres: mostra 40 e "…".
        p.lista.colunas[0].titulo = format!("={}", "a".repeat(60));
        let com_corte = resumo_do_perfil(&chegado(p.clone())).alertas;
        assert!(
            com_corte
                .as_str()
                .contains(&format!("\"={}…\"", "a".repeat(39)))
        );
        // Com a lista desligada, nada é escrito: nada a avisar.
        p.lista.colunas[0].titulo = "=A1+1".to_owned();
        p.identificacao.saidas.lista = false;
        assert_eq!(resumo_do_perfil(&chegado(p)).alertas.as_str(), "");
    }

    // --------------------------------------------------------------------------------------
    // A janela de verdade, sem desenhar (o molde é o de `exportacao_ui`).
    // --------------------------------------------------------------------------------------

    struct Plataforma(std::time::Instant);

    impl slint::platform::Platform for Plataforma {
        fn create_window_adapter(
            &self,
        ) -> Result<std::rc::Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
            use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }

        fn duration_since_start(&self) -> std::time::Duration {
            self.0.elapsed()
        }
    }

    /// Cria o que os `if` da tela pedem e roda os `changed` e os `init`.
    fn assentar(app: &Janela) {
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            // Um evento sem efeito: antes de entregá-lo o Slint monta o que falta na tela.
            app.window()
                .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                    position: slint::LogicalPosition::new(1.0, 1.0),
                });
        }
    }

    fn tecla(app: &Janela, texto: impl Into<slint::SharedString>) {
        use slint::platform::WindowEvent;
        let text = texto.into();
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        assentar(app);
    }

    fn clique(app: &Janela, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        assentar(app);
    }

    #[test]
    fn com_a_janela_de_importar_aberta_o_teclado_nao_chega_a_tela_de_baixo() {
        use slint::platform::Key;
        use std::cell::Cell;
        use std::rc::Rc;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        g.set_perfis(slint::ModelRc::new(slint::VecModel::from(perfis)));
        g.set_perfil_indice(4);
        g.set_perfil_de_fabrica(false);
        g.set_editando(true);
        g.set_visivel(true);
        assentar(&app);

        // O seletor de perfil recebe o teclado, como na tela de exportação.
        let perfil = || g.get_perfil_indice();
        let mut voltas = 0;
        while perfil() == 4 {
            tecla(&app, Key::Tab);
            tecla(&app, Key::DownArrow);
            voltas += 1;
            assert!(voltas < 200, "o Tab não chega ao seletor de perfil");
        }
        g.set_perfil_indice(4);
        assentar(&app);

        let escolheu = Rc::new(Cell::new(0));
        {
            let escolheu = escolheu.clone();
            g.on_escolher_perfil(move |_| escolheu.set(escolheu.get() + 1));
        }
        let cancelou = Rc::new(Cell::new(0));
        {
            let cancelou = cancelou.clone();
            g.on_importar_perfil_cancelar(move || cancelou.set(cancelou.get() + 1));
        }

        // Com a janela de importar aberta, a seta, o Tab, o Enter e o espaço não chegam ao seletor.
        g.set_importando_perfil(true);
        g.set_imp_perfil_vale(true);
        g.set_imp_perfil_nome("Central Norte".into());
        assentar(&app);
        for k in [Key::DownArrow, Key::Tab, Key::Return] {
            tecla(&app, k);
        }
        tecla(&app, " ");
        assert_eq!(escolheu.get(), 0, "o seletor recebeu o teclado");
        assert_eq!(perfil(), 4, "a seta trocou o perfil com a janela aberta");

        // O Esc cancela a janela, uma vez.
        tecla(&app, Key::Escape);
        assert_eq!(cancelou.get(), 1, "o Esc não cancelou a janela");
    }

    #[test]
    fn aceitar_pela_tela_limpa_o_que_era_do_outro_perfil() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.show().expect("mostra");
        let raiz = pasta_temp("aceitar-tela");
        let caminho = arquivo_do_perfil_de_teste(&raiz, "Central Norte", |_| {});
        let mut t = tela(&raiz);
        let projeto = modelo::Projeto::novo("Teste");
        let previa = || ProjetoDaPrevia {
            projeto: &projeto,
            versao: (0, 0),
        };
        let g = app.global::<Exportacao>();

        // Nome livre: os dois campos da marca (Quem testou e O que foi testado) somem, o modo de duplicar ou
        // renomear também, o perfil é o importado, e a janela fecha.
        t.abrir_perfil(&caminho).expect("lê");
        g.set_importando_perfil(true);
        g.set_imp_perfil_vale(true);
        g.set_teste_quem("Ana".into());
        g.set_teste_o_que("colei 12 peças".into());
        g.set_modo_nome("duplicar".into());
        aceitar_importacao_de_perfil(&app, &mut t, previa(), "Central Norte");
        assert_eq!(g.get_teste_quem().as_str(), "");
        assert_eq!(g.get_teste_o_que().as_str(), "");
        assert_eq!(g.get_modo_nome().as_str(), "");
        assert_eq!(g.get_ed().nome.as_str(), "Central Norte");
        assert!(!g.get_importando_perfil(), "a janela devia fechar");

        // Nome que já existe: a janela continua, o digitado e o modo de duplicar ficam, e a situação diz por quê.
        t.abrir_perfil(&caminho).expect("lê");
        g.set_importando_perfil(true);
        g.set_imp_perfil_vale(true);
        g.set_teste_quem("Ana".into());
        g.set_teste_o_que("colei 12 peças".into());
        g.set_modo_nome("duplicar".into());
        aceitar_importacao_de_perfil(&app, &mut t, previa(), "Central Norte");
        assert!(g.get_importando_perfil(), "a janela não devia fechar");
        assert_eq!(g.get_teste_quem().as_str(), "Ana");
        assert_eq!(g.get_teste_o_que().as_str(), "colei 12 peças");
        assert_eq!(g.get_modo_nome().as_str(), "duplicar");
        assert!(!g.get_imp_perfil_vale());
        assert!(
            g.get_imp_perfil_situacao()
                .as_str()
                .starts_with("Não foi importado:"),
            "{}",
            g.get_imp_perfil_situacao()
        );
    }

    #[test]
    fn importar_fica_travado_com_edicao_nao_salva() {
        use std::cell::Cell;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        g.set_importando_perfil(true);
        g.set_imp_perfil_vale(true);
        g.set_imp_perfil_nome("Central Norte".into());
        let aceitou = std::rc::Rc::new(Cell::new(0));
        {
            let aceitou = aceitou.clone();
            g.on_importar_perfil_aceitar(move |_| aceitou.set(aceitou.get() + 1));
        }
        assentar(&app);

        // Com edição não salva, o "Importar" não aceita, por mais que se clique nele.
        g.set_ed_mudou(true);
        assentar(&app);
        for y in (500..=720).step_by(10) {
            clique(&app, 414.0, y as f32);
        }
        assert_eq!(aceitou.get(), 0, "o Importar aceita com edição não salva");

        // Sem edição não salva e com o nome livre, o mesmo clique aceita.
        g.set_ed_mudou(false);
        assentar(&app);
        for y in (500..=720).step_by(10) {
            clique(&app, 414.0, y as f32);
        }
        assert!(aceitou.get() >= 1, "o Importar não está ali: pare e relate");

        // Com o nome que não vale, o "Importar" fica desligado.
        aceitou.set(0);
        g.set_imp_perfil_vale(false);
        assentar(&app);
        for y in (500..=720).step_by(10) {
            clique(&app, 414.0, y as f32);
        }
        assert_eq!(aceitou.get(), 0, "o Importar aceita nome que não vale");
    }

    #[test]
    fn motivo_de_salvar_diz_o_primeiro_problema_e_conta_os_outros() {
        use fabricacao::perfil::ErroPerfil;

        let problema = |i: usize| ErroPerfil {
            campo: format!("lista.colunas[{i}].titulo"),
            mensagem: "está vazio".to_owned(),
        };
        let primeiro = texto_do_problema(&problema(0));

        let um = ErroDoArquivoDePerfil::Problemas {
            primeiros: vec![problema(0)],
            outros: 0,
        };
        assert_eq!(motivo_de_salvar(&um), primeiro);

        let dois = ErroDoArquivoDePerfil::Problemas {
            primeiros: vec![problema(0), problema(1)],
            outros: 0,
        };
        assert_eq!(motivo_de_salvar(&dois), format!("{primeiro} (e mais 1)"));

        // 25 problemas: 20 na lista e 5 de fora dela. O "e mais" conta os 24 que sobram.
        let muitos = ErroDoArquivoDePerfil::Problemas {
            primeiros: (0..20).map(problema).collect(),
            outros: 5,
        };
        assert_eq!(motivo_de_salvar(&muitos), format!("{primeiro} (e mais 24)"));

        // Um erro que não é de problema sai como antes.
        let outro = ErroDoArquivoDePerfil::VersaoInvalida;
        assert_eq!(motivo_de_salvar(&outro), outro.to_string());
    }

    #[test]
    fn erro_de_salvar_vai_para_a_linha_do_editor_so_sem_problema_da_edicao() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.show().expect("mostra");
        let raiz = pasta_temp("erro-salvar");
        let mut t = tela(&raiz);
        let g = app.global::<Exportacao>();
        let motivo = "o perfil do arquivo tem problemas";
        let texto = "O perfil não foi salvo em arquivo: o perfil do arquivo tem problemas.";

        // Editor aberto e sem problema da edição: a linha de mensagem do editor.
        g.set_editando(true);
        g.set_ed_problema("".into());
        mostrar_erro_de_salvar(&app, &mut t, motivo);
        assert_eq!(g.get_ed_mensagem().as_str(), texto);
        assert!(g.get_ed_erro());
        assert_eq!(t.resultado, "");

        // Editor aberto com problema da edição: essa linha já a cobre, e o motivo vai para o resultado.
        g.set_ed_mensagem("".into());
        g.set_ed_problema("Nome: está vazio".into());
        mostrar_erro_de_salvar(&app, &mut t, motivo);
        assert_eq!(g.get_ed_mensagem().as_str(), "");
        assert_eq!(t.resultado, texto);

        // Sem o editor aberto: o motivo vai para o resultado.
        t.resultado.clear();
        g.set_editando(false);
        g.set_ed_problema("".into());
        mostrar_erro_de_salvar(&app, &mut t, motivo);
        assert_eq!(g.get_ed_mensagem().as_str(), "");
        assert_eq!(t.resultado, texto);
    }
    #[test]
    fn teclado_no_nome_da_janela_de_importar() {
        use slint::platform::Key;
        use std::cell::Cell;
        use std::rc::Rc;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        g.set_perfis(slint::ModelRc::new(slint::VecModel::from(perfis)));
        g.set_perfil_indice(4);
        g.set_perfil_de_fabrica(false);
        g.set_editando(true);
        g.set_visivel(true);

        let escolheu = Rc::new(Cell::new(0));
        {
            let escolheu = escolheu.clone();
            g.on_escolher_perfil(move |_| escolheu.set(escolheu.get() + 1));
        }
        let cancelou = Rc::new(Cell::new(0));
        {
            let cancelou = cancelou.clone();
            g.on_importar_perfil_cancelar(move || cancelou.set(cancelou.get() + 1));
        }

        g.set_importando_perfil(true);
        g.set_imp_perfil_vale(true);
        g.set_imp_perfil_nome("Central Norte".into());
        assentar(&app);

        // Um clique no campo do nome põe o foco nele. Y 575: no meio do campo, em 1366x768.
        clique(&app, 600.0, 575.0);
        tecla(&app, Key::Tab);
        tecla(&app, "z");
        assert_eq!(
            g.get_imp_perfil_nome().as_str(),
            "Central Nortez",
            "o Tab e a letra não chegaram ao campo do nome"
        );
        assert_eq!(
            g.get_perfil_indice(),
            4,
            "o Tab ou a letra trocaram o perfil"
        );
        assert_eq!(escolheu.get(), 0, "o seletor recebeu o teclado");

        // O Esc cancela a janela, uma vez.
        tecla(&app, Key::Escape);
        assert_eq!(cancelou.get(), 1, "o Esc não cancelou a janela");

        // Fechada a janela, a seta para baixo não troca o perfil.
        g.set_importando_perfil(false);
        assentar(&app);
        tecla(&app, Key::DownArrow);
        assert_eq!(
            g.get_perfil_indice(),
            4,
            "a seta trocou o perfil depois de fechar a janela"
        );
        // O foco voltou ao lugar certo: o Tab vai ao Perfil, e aí a seta troca o perfil.
        tecla(&app, Key::Tab);
        tecla(&app, Key::DownArrow);
        assert_eq!(
            g.get_perfil_indice(),
            5,
            "o Tab não foi ao Perfil depois de fechar a janela"
        );
    }
}
