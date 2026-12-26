//! Objetos de malha importados e recursos (texturas e malhas guardadas uma vez só).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
use crate::apresentacao::Etiqueta;
use crate::geometria::Transformacao;
use crate::id::Id;

/// Textura ou malha guardada uma vez só no arquivo, identificada pelo próprio conteúdo
/// (fica em `recursos/<hash>.<extensao>` dentro do pacote).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recurso {
    /// Impressão digital do conteúdo em hexadecimal (o algoritmo é do pacote `arquivo`).
    pub hash: String,
    /// Extensão sem ponto, que também diz o tipo (`png`, `jpg`, `glb`...).
    pub extensao: String,
    /// Nome do arquivo de onde veio.
    pub nome_original: String,
}

/// Eixo local de um objeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eixo {
    X,
    Y,
    Z,
}

/// Dicas de chapa vindas do plugin do SketchUp. Geram só uma sugestão: o objeto de malha nunca
/// vira chapa sozinho.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DicasChapa {
    pub comprimento: f64,
    pub largura: f64,
    pub espessura: f64,
    /// Nome do material como veio do plugin.
    pub material: Option<String>,
    /// Eixo local da malha que corresponde à espessura.
    pub eixo_espessura: Eixo,
}

/// Uma parte da cena importada: um nó com malha ou um corpo solto dele. Os índices são os da
/// cena lida do recurso (`Cena::nos` e `No::corpos` do pacote `importador`), então só valem
/// para a mesma unidade ([`ObjetoMalha::mm_por_unidade`]) com que a cena foi lida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParteDaMalha {
    /// Índice do nó em `Cena::nos`.
    pub no: usize,
    /// Índice do corpo solto em `No::corpos`; `None` = a malha inteira do nó (todos os
    /// corpos, se houver mais de um).
    pub corpo: Option<usize>,
}

/// Menor `mm_por_unidade` aceito (um micrômetro por unidade do arquivo).
pub const MM_POR_UNIDADE_MINIMO: f64 = 1e-6;
/// Maior `mm_por_unidade` aceito (um milhão de metros por unidade): além disso a cena é
/// degenerada (coordenadas que estouram a precisão).
pub const MM_POR_UNIDADE_MAXIMO: f64 = 1e9;
/// Quantas partes ocultas (e partes em quarentena / impressões) um objeto de malha pode ter:
/// acima disso o arquivo é tratado como hostil. Um modelo de 100 mil nós com 10 corpos cada cabe.
pub const MAX_PARTES_OCULTAS: usize = 1_000_000;
/// Quantos códigos de quarentena um objeto de malha pode listar no máximo.
pub const MAX_CODIGOS_QUARENTENA: usize = 1_024;

/// Quarentena de um objeto de malha inteiro: os códigos `B..` que causaram o isolamento,
/// ordenados, sem repetição e nunca vazios. Guardados em texto para `modelo` não depender de
/// `inspecao`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quarentena {
    pub codigos: Vec<String>,
}

/// Chave que identifica o laudo de inspeção guardado no pacote `.axarq`, em
/// `laudos/<hash>-<mm_por_unidade em texto canônico>-v<versao>.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChaveDoLaudo {
    /// SHA-256 em hexadecimal minúsculo (64 caracteres) do recurso examinado.
    pub hash_recurso: String,
    /// Unidade em milímetros por unidade usada no exame (finito, em
    /// [`MM_POR_UNIDADE_MINIMO`]..=[`MM_POR_UNIDADE_MAXIMO`]).
    pub mm_por_unidade: f64,
    /// Versão das regras de inspeção (`inspecao::VERSAO_REGRAS_PADRAO`) usada no exame.
    pub versao_regras: u32,
}

impl ChaveDoLaudo {
    /// Texto canônico de `mm_por_unidade` usado no nome do arquivo do laudo dentro de `laudos/`.
    pub fn mm_canonico(mm_por_unidade: f64) -> String {
        let v = if mm_por_unidade == 0.0 {
            0.0
        } else {
            mm_por_unidade
        };
        format!("{v}")
    }

    /// Nome do arquivo do laudo dentro da pasta `laudos/` do pacote `.axarq`:
    /// `<hash>-<mm_por_unidade em texto canônico>-v<versao>.json`.
    pub fn nome_arquivo(&self) -> String {
        format!(
            "{}-{}-v{}.json",
            self.hash_recurso,
            Self::mm_canonico(self.mm_por_unidade),
            self.versao_regras
        )
    }
}

/// A impressão de uma parte oculta (ou em quarentena), gravada na importação: o que a parte era
/// **naquela** leitura do modelo. Os índices de [`ParteDaMalha`] dependem do algoritmo e dos
/// parâmetros do importador; ao abrir o projeto, se a leitura de hoje não der a mesma impressão:
/// - para partes ocultas: a parte **não** é escondida (melhor mostrar a decoração duplicada sobre
///   a chapa do que sumir com outra peça) e o programa avisa;
/// - para partes em quarentena: a parte **continua isolada** (o seguro é manter em quarentena) e
///   o programa avisa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpressaoDaParte {
    /// A parte a que a impressão pertence.
    pub parte: ParteDaMalha,
    /// Quantos triângulos tem o nó (ou o corpo solto).
    pub triangulos: u32,
    /// Caixa da parte no mundo (mínimo x, y, z e máximo x, y, z), em décimos de milímetro, com
    /// o eixo para cima e a unidade já aplicados e a posição do objeto fora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caixa: Option<[i64; 6]>,
}

fn eh_falso(v: &bool) -> bool {
    !*v
}

/// Maior nome de arquivo recebido guardado, em caracteres (ver [`ArquivoRecebido::novo`]).
pub const LIMITE_NOME_DO_ARQUIVO: usize = 300;

/// Impressão digital de um arquivo que a pessoa trouxe para o projeto: o nome, o tamanho e o SHA-256.
/// Os bytes não ficam no projeto. Serve para saber de onde o bloco veio e para conferir se um arquivo é
/// o mesmo; é o arquivo principal, então num OBJ com .mtl é só o .obj.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArquivoRecebido {
    /// Nome do arquivo, sem a pasta.
    pub nome: String,
    /// Tamanho em bytes.
    pub tamanho: u64,
    /// SHA-256 do conteúdo em hexadecimal minúsculo (64 caracteres).
    pub sha256: String,
}

impl ArquivoRecebido {
    /// Monta a impressão digital arrumando só o nome, para o registro nunca impedir uma importação: fica
    /// o trecho depois da última `/` ou `\`, saem os caracteres proibidos no crédito (controle, marcas de
    /// direção, largura zero e formatação invisível, ver [`caractere_proibido_no_credito`]), tira os espaços
    /// das pontas, corta em [`LIMITE_NOME_DO_ARQUIVO`] caracteres e, se sobrar vazio, vale `"arquivo"`.
    pub fn novo(nome: &str, tamanho: u64, sha256: String) -> Self {
        let sem_pasta = nome.rsplit(['/', '\\']).next().unwrap_or("");
        let sem_controle: String = sem_pasta
            .chars()
            .filter(|c| !caractere_proibido_no_credito(*c))
            .collect();
        let cortado: String = sem_controle
            .trim()
            .chars()
            .take(LIMITE_NOME_DO_ARQUIVO)
            .collect();
        let nome = if cortado.is_empty() {
            "arquivo".to_owned()
        } else {
            cortado
        };
        Self {
            nome,
            tamanho,
            sha256,
        }
    }
}

/// Modelo importado (glTF, OBJ, Collada, 3DS ou plugin do SketchUp), guardado como recurso.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetoMalha {
    pub ambiente: Id<Ambiente>,
    /// A malha (.glb) guardada no arquivo (versão limpa quando passou pela inspeção).
    pub recurso: Id<Recurso>,
    pub nome: String,
    /// Posição e rotação do objeto, **relativa ao piso do nível do ambiente** (como a do
    /// [`Movel`]): a cota Z é a altura acima desse piso, então a decoração num pavimento elevado
    /// fica no piso dele. A cota absoluta na obra é `Projeto::posicao_da_malha_na_obra`. A
    /// importação põe a base no piso do ambiente (Z mínimo = 0) e a reimportação do IFC lê a cota
    /// do mesmo jeito.
    pub posicao: Transformacao,
    pub dicas: Option<DicasChapa>,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Partes do modelo que **não** aparecem nem entram na seleção: as que viraram chapa na
    /// importação (a decoração é só o resto). Vazio = o modelo inteiro. Ausente no JSON vale
    /// vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partes_ocultas: Vec<ParteDaMalha>,
    /// Quantos milímetros vale uma unidade do arquivo, quando a pessoa escolheu a unidade
    /// (OBJ e 3DS não dizem a unidade; glTF e Collada dizem e não entram aqui). `None` = a
    /// do arquivo (para OBJ e 3DS, milímetro). Precisa estar entre [`MM_POR_UNIDADE_MINIMO`] e
    /// [`MM_POR_UNIDADE_MAXIMO`]. Ausente
    /// no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mm_por_unidade: Option<f64>,
    /// A impressão de cada parte de [`ObjetoMalha::partes_ocultas`] no momento da importação
    /// (ver [`ImpressaoDaParte`]). Ausente no JSON vale vazio (projetos antigos): as partes sem
    /// impressão são escondidas como sempre. No máximo [`MAX_PARTES_OCULTAS`], sem partes
    /// repetidas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impressoes_das_partes: Vec<ImpressaoDaParte>,
    /// Bloco inteiro isolado em quarentena. Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarentena: Option<Quarentena>,
    /// Partes do bloco isoladas em quarentena (ordenadas, sem repetição, no máximo
    /// [`MAX_PARTES_OCULTAS`]). Ausente no JSON vale vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partes_em_quarentena: Vec<ParteDaMalha>,
    /// Impressões das partes em quarentena (ordenadas por `parte`, sem repetição, no máximo
    /// [`MAX_PARTES_OCULTAS`]). Se a impressão não conferir ao reabrir, a parte continua isolada
    /// e o programa avisa. Ausente no JSON vale vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impressoes_das_partes_em_quarentena: Vec<ImpressaoDaParte>,
    /// A pessoa apertou "Liberar mesmo assim": o bloco não volta à quarentena por laudo.
    /// Ausente no JSON vale `false`.
    #[serde(default, skip_serializing_if = "eh_falso")]
    pub liberado_pela_pessoa: bool,
    /// O arquivo original como veio, guardado apenas quando alguma correção automática mudou o
    /// visual. Precisa existir na tabela de recursos e ser diferente de `recurso`. Só dos projetos até a
    /// versão 26, que guardavam os bytes do original; o programa não o cria mais.
    /// Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurso_original: Option<Id<Recurso>>,
    /// De qual arquivo o bloco veio (ver [`ArquivoRecebido`]). `None` = não se sabe, ou a malha foi
    /// gerada pelo programa. Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arquivo_original: Option<ArquivoRecebido>,
    /// Chave do laudo de inspeção guardado em `laudos/` no pacote `.axarq`.
    /// Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laudo: Option<ChaveDoLaudo>,
    /// Receita do eletrodoméstico gerado por código (ver [`ObjetoParametrico`]): o `recurso` é o
    /// GLB que ela gerou. `None` = decoração comum. Ausente no JSON vale `None`; receita que este
    /// programa não entende também vira `None` ao ler (o objeto segue como decoração).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "ler_parametrico"
    )]
    pub parametrico: Option<ObjetoParametrico>,
    /// Crédito do objeto do acervo (a CC-BY 4.0 exige). Ausente no JSON vale `None`: CC0, Apache
    /// e objeto desenhado não gravam nada. Ver [`CreditoDoObjeto`].
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "ler_credito"
    )]
    pub credito: Option<CreditoDoObjeto>,
}

/// Crédito de um objeto do acervo, gravado junto dele no projeto: autor, título original com link,
/// licença com link e o que foi alterado. A inserção copia do item do acervo; reimportar a malha ou
/// trocá-la por arquivo do usuário tira o crédito.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditoDoObjeto {
    /// Título da obra original.
    pub titulo: String,
    pub autor: String,
    /// Página da obra (https, quando o acervo a traz assim).
    pub url: String,
    /// Código da licença, ex.: `CC-BY-4.0`.
    pub licenca: String,
    /// O que foi mudado no original.
    pub alterado: String,
    /// Quem publicou (o site ou a fonte).
    pub fonte: String,
    /// Aviso do licenciador (copyright, isenção de garantia) que veio com a obra. Campo opcional: a
    /// CC-BY 4.0 manda manter o que o licenciador pôs junto. Ausente não é gravado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso: Option<String>,
}

/// Teto de cada texto do crédito lido do arquivo (título, autor, fonte, licença). Texto maior é cortado:
/// o crédito nunca impede abrir o projeto.
pub const LIMITE_TEXTO_DO_CREDITO: usize = 300;
/// Teto da url do crédito lida do arquivo. Url acima disso vira vazia (não vira link); não é cortada.
pub const LIMITE_URL_DO_CREDITO: usize = 2048;
/// Teto do `alterado` lido do arquivo: 600 caracteres do licenciador mais o que o programa acrescenta
/// (ver [`CreditoDoObjeto::registrar_mudanca_da_malha`]). Nunca corta o texto do licenciador.
pub const LIMITE_ALTERADO_DO_CREDITO: usize = 800;
/// Teto do aviso do licenciador lido do arquivo.
pub const LIMITE_AVISO_DO_CREDITO: usize = 600;
/// Frase que a malha do acervo traz quando não mudou; some quando o programa muda a malha.
const FRASE_MALHA_SEM_MUDANCA: &str = "malha sem mudança";
/// Trechos que o programa acrescenta ao `alterado` quando muda a malha de um objeto com crédito: um por
/// operação. Todo caminho usa estes; não escreva outro texto no lugar.
pub const TRECHO_MALHA_SIMPLIFICADA: &str = "; malha simplificada no Axiordos Arq";
pub const TRECHO_MALHA_CORRIGIDA: &str = "; malha corrigida no Axiordos Arq";
pub const TRECHO_TEXTURAS_REDUZIDAS: &str = "; texturas reduzidas no Axiordos Arq";
pub const TRECHO_PARTES_REMOVIDAS: &str = "; partes removidas no Axiordos Arq";

/// Acha a frase "malha sem mudança" (sem diferenciar maiúsculas e minúsculas, acentuadas ou não) e devolve
/// o início e o fim dela no texto.
fn achar_frase_sem_mudanca(texto: &str) -> Option<(usize, usize)> {
    let frase: Vec<char> = FRASE_MALHA_SEM_MUDANCA.chars().collect();
    texto.char_indices().find_map(|(inicio, _)| {
        let mut fim = inicio;
        let mut trecho = texto[inicio..].chars();
        for letra in &frase {
            let c = trecho.next()?;
            if !c.to_lowercase().eq(std::iter::once(*letra)) {
                return None;
            }
            fim += c.len_utf8();
        }
        Some((inicio, fim))
    })
}

/// Junta o que sobrou antes e depois de um trecho tirado. Sem espaço logo depois de "(" ou "[", e sem espaço antes
/// de pontuação ("GLB. Cor nova"). Lado vazio não deixa espaço.
fn juntar_sobras(antes: &str, depois: &str) -> String {
    let depois = depois.trim_start();
    if depois.is_empty() {
        antes.to_owned()
    } else if antes.is_empty() {
        depois
            .trim_start_matches([';', ',', '.'])
            .trim_start()
            .to_owned()
    } else if antes.ends_with(['(', '[']) || depois.starts_with(['.', ';', ',', ':', ')', ']']) {
        format!("{antes}{depois}")
    } else {
        format!("{antes} {depois}")
    }
}

/// Pares de parêntese que a frase pode estar dentro: "(malha sem mudança)" e "[malha sem mudança]".
const PARES_DE_PARENTESE: [(char, char); 2] = [('(', ')'), ('[', ']')];

/// Tira um separador ("; ", ", " ou ". ") que ficou logo antes de onde a frase estava. Só um: "(tons etc.; malha
/// sem mudança)" deixa "(tons etc.)", com o ponto da abreviação.
fn tirar_separador_final(antes: &str) -> &str {
    antes
        .strip_suffix([';', ',', '.'])
        .unwrap_or(antes)
        .trim_end()
}

/// Tira de `texto` a frase que vai de `inicio` a `fim` e a pontuação ou o parêntese que ficaria solto junto dela.
/// Casos: a frase inteira dentro de um par ("(malha sem mudança)" sai com o par); o começo de um par ("[malha sem
/// mudança; cor ajustada]" vira "[cor ajustada]"); o fim de um par ("(cor ajustada; malha sem mudança)" vira
/// "(cor ajustada)"); e frase solta ("x; malha sem mudança" vira "x").
fn tirar_frase_em(texto: &str, inicio: usize, fim: usize) -> String {
    let antes = texto.get(..inicio).unwrap_or("").trim_end();
    let depois = texto.get(fim..).unwrap_or("").trim_start();
    // Pontuação logo depois da frase ("malha sem mudança.)") não impede achar o fecho do par.
    let depois_sem_pontuacao = depois.trim_start_matches([';', ',', '.']).trim_start();
    // (1) A frase inteira estava dentro do par: o par sai junto.
    for (abre, fecha) in PARES_DE_PARENTESE {
        if let (Some(sem_abre), Some(resto)) = (
            antes.strip_suffix(abre),
            depois_sem_pontuacao.strip_prefix(fecha),
        ) {
            return juntar_sobras(sem_abre.trim_end(), resto);
        }
    }
    // (2) A frase abre o par e há texto depois dela dentro do par: o par fica aberto.
    if !depois_sem_pontuacao.is_empty()
        && PARES_DE_PARENTESE
            .iter()
            .any(|(abre, _)| antes.ends_with(*abre))
    {
        return format!("{antes}{depois_sem_pontuacao}");
    }
    // (3) A frase fecha o par: o separador antes dela sai, e o fecho fica.
    for (_, fecha) in PARES_DE_PARENTESE {
        if let Some(resto) = depois_sem_pontuacao.strip_prefix(fecha) {
            let fechado = format!("{}{fecha}", tirar_separador_final(antes));
            return juntar_sobras(&fechado, resto);
        }
    }
    // (4) Frase solta, sem parêntese.
    let depois = depois
        .strip_prefix(|c: char| matches!(c, ';' | ',' | '.'))
        .unwrap_or(depois)
        .trim_start();
    if depois.is_empty() {
        return antes
            .trim_end_matches([';', ',', '('])
            .trim_end()
            .to_owned();
    }
    juntar_sobras(antes, depois)
}

/// Tira a frase "malha sem mudança" de um texto, onde quer que ela esteja: entre parênteses, no meio ou
/// no fim de uma frase, com ou sem ponto ou maiúscula. Não deixa parêntese vazio nem pontuação solta. Texto
/// sem a frase volta igual, sem mexer em espaços.
fn tirar_frase_sem_mudanca(texto: &str) -> String {
    if achar_frase_sem_mudanca(texto).is_none() {
        return texto.to_owned();
    }
    let mut atual = texto.to_owned();
    // Cada volta tira pelo menos a frase inteira, então o texto encurta e o laço termina.
    while let Some((inicio, fim)) = achar_frase_sem_mudanca(&atual) {
        atual = tirar_frase_em(&atual, inicio, fim);
    }
    atual.trim().to_owned()
}

impl CreditoDoObjeto {
    /// Acrescenta ao `alterado` o que o programa fez na malha, uma vez só: `trecho` começa com "; " (por
    /// exemplo, "; malha simplificada no Axiordos Arq"). A frase "malha sem mudança" é tirada, porque deixou
    /// de ser verdade, com ou sem parênteses e pontuação (ver [`tirar_frase_sem_mudanca`]). Se o trecho já
    /// está lá, nada muda; se não cabe no teto, também não (o texto do licenciador nunca é cortado).
    pub fn registrar_mudanca_da_malha(&mut self, trecho: &str) {
        let trecho = trecho.trim_start_matches(['.', ';', ' ']);
        let mut novo = tirar_frase_sem_mudanca(&self.alterado);
        if novo.contains(trecho) {
            self.alterado = novo;
            return;
        }
        if !novo.is_empty() {
            novo.push_str("; ");
        }
        novo.push_str(trecho);
        if novo.chars().count() <= LIMITE_ALTERADO_DO_CREDITO {
            self.alterado = novo;
        }
    }
}

impl ObjetoMalha {
    /// Registra no crédito (se o objeto tem um) que a malha mudou. Todo caminho que troca a malha chama
    /// isto, dentro da mesma transação, para que desfazer leve o texto de volta junto.
    pub fn registrar_mudanca_de_malha(&mut self, trecho: &str) {
        if let Some(credito) = self.credito.as_mut() {
            credito.registrar_mudanca_da_malha(trecho);
        }
    }
}

impl ObjetoMalha {
    /// Verdadeiro quando o bloco inteiro está isolado em quarentena.
    pub fn em_quarentena(&self) -> bool {
        self.quarentena.is_some()
    }

    /// Verdadeiro quando o bloco inteiro ou alguma de suas partes está em quarentena.
    pub fn tem_quarentena(&self) -> bool {
        self.quarentena.is_some() || !self.partes_em_quarentena.is_empty()
    }
}

/// Acabamento de um eletrodoméstico gerado por código.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcabamentoDoObjeto {
    Inox,
    Branco,
    Preto,
    /// Metal cromado (torneiras, chuveiros, perfis de box).
    Cromado,
}

/// Como são as portas de uma geladeira: uma porta, duas (freezer em cima ou embaixo) ou duas lado a lado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortasDaGeladeira {
    Uma,
    Duplex,
    Inversa,
    LadoALado,
}

/// Por onde a lavadora abre: pela frente (porta redonda) ou por cima (tampa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AberturaDaLavadora {
    Frontal,
    Superior,
}

/// Como é a cuba de banheiro: de apoio (redonda ou retangular, sobre o tampo) ou de embutir (a
/// borda assenta no tampo e a cuba pende abaixo dele).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaDaCuba {
    ApoioRedonda,
    ApoioRetangular,
    Embutir,
}

/// Como a torneira é montada: na bancada (bica baixa ou alta) ou na parede.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MontagemDaTorneira {
    BancadaBaixa,
    BancadaAlta,
    Parede,
}

/// O tipo de um eletrodoméstico gerado por código e o que o diferencia (portas, bocas, indução,
/// abertura, coluna, pé...). O JSON usa a etiqueta `tipo` (`{"tipo": "fogao", "bocas": 4}`). Os
/// tipos de louça e metal (PR 7) vêm depois dos eletrodomésticos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoParametrico {
    Geladeira { portas: PortasDaGeladeira },
    Fogao { bocas: u8 },
    Cooktop { bocas: u8, inducao: bool },
    Forno,
    MicroOndas,
    Coifa { ilha: bool },
    LavaLoucas,
    Lavadora { abertura: AberturaDaLavadora },
    Secadora,
    Tanque { com_coluna: bool },
    Televisor { com_pe: bool },
    ArCondicionado,
    Bacia { com_caixa: bool },
    CubaDeBanheiro { forma: FormaDaCuba },
    Lavatorio { com_coluna: bool },
    PiaDeCozinha { duas_cubas: bool },
    Torneira { montagem: MontagemDaTorneira },
    Chuveiro { de_parede: bool },
    BoxDeVidro { de_canto: bool },
    Banheira { de_embutir: bool },
}

/// A receita de um eletrodoméstico gerado por código: a medida do que o manual diz (largura,
/// profundidade, altura em mm, nessa ordem, eixos X, Y e Z), a folga total do nicho em cada eixo
/// e o acabamento. O `ObjetoMalha` guarda a receita junto do GLB que ela gerou. A biblioteca da empresa
/// guarda a mesma receita em JSON e a lê de volta com o mesmo formato (quem lê confere com `e_valida`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetoParametrico {
    pub tipo: TipoParametrico,
    /// Largura, profundidade e altura (X, Y, Z), em mm.
    pub medida_mm: [f64; 3],
    /// Folga total do nicho em cada eixo, em mm (pode ser negativa: embutidos).
    pub folga_mm: [f64; 3],
    pub acabamento: AcabamentoDoObjeto,
}

/// Faixas de medida (mm) aceitas por tipo, em X, Y e Z, para validar e para a tela: faixas largas
/// que cobrem os tamanhos comuns, não as medidas de um fabricante.
pub fn limites_do_tipo(tipo: &TipoParametrico) -> [[f64; 2]; 3] {
    match tipo {
        TipoParametrico::Geladeira { .. } => [[450.0, 1300.0], [450.0, 950.0], [700.0, 2300.0]],
        TipoParametrico::Fogao { .. } => [[400.0, 1200.0], [400.0, 900.0], [500.0, 1200.0]],
        TipoParametrico::Cooktop { .. } => [[200.0, 1200.0], [300.0, 700.0], [60.0, 200.0]],
        TipoParametrico::Forno => [[400.0, 900.0], [350.0, 700.0], [300.0, 900.0]],
        TipoParametrico::MicroOndas => [[300.0, 700.0], [250.0, 600.0], [150.0, 500.0]],
        TipoParametrico::Coifa { .. } => [[400.0, 1500.0], [300.0, 900.0], [300.0, 1200.0]],
        TipoParametrico::LavaLoucas => [[400.0, 900.0], [400.0, 800.0], [600.0, 1000.0]],
        TipoParametrico::Lavadora { .. } | TipoParametrico::Secadora => {
            [[400.0, 900.0], [400.0, 900.0], [600.0, 1200.0]]
        }
        TipoParametrico::Tanque { .. } => [[400.0, 1200.0], [300.0, 800.0], [200.0, 1000.0]],
        TipoParametrico::Televisor { .. } => [[400.0, 2500.0], [30.0, 400.0], [300.0, 1200.0]],
        TipoParametrico::ArCondicionado => [[500.0, 1200.0], [150.0, 400.0], [200.0, 500.0]],
        TipoParametrico::Bacia { com_caixa } => {
            if *com_caixa {
                [[300.0, 500.0], [500.0, 800.0], [600.0, 900.0]]
            } else {
                [[300.0, 500.0], [400.0, 700.0], [350.0, 500.0]]
            }
        }
        TipoParametrico::CubaDeBanheiro { forma } => match forma {
            FormaDaCuba::ApoioRedonda => [[300.0, 600.0], [300.0, 600.0], [80.0, 250.0]],
            FormaDaCuba::ApoioRetangular => [[350.0, 700.0], [250.0, 500.0], [80.0, 250.0]],
            FormaDaCuba::Embutir => [[300.0, 700.0], [250.0, 500.0], [120.0, 250.0]],
        },
        TipoParametrico::Lavatorio { com_coluna } => {
            if *com_coluna {
                [[400.0, 700.0], [300.0, 600.0], [700.0, 1000.0]]
            } else {
                [[350.0, 600.0], [250.0, 450.0], [120.0, 200.0]]
            }
        }
        TipoParametrico::PiaDeCozinha { duas_cubas } => {
            let l = if *duas_cubas {
                [700.0, 1100.0]
            } else {
                [400.0, 700.0]
            };
            [l, [350.0, 500.0], [120.0, 250.0]]
        }
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa => [[40.0, 80.0], [120.0, 200.0], [150.0, 200.0]],
            MontagemDaTorneira::BancadaAlta => [[40.0, 80.0], [180.0, 300.0], [300.0, 400.0]],
            MontagemDaTorneira::Parede => [[40.0, 120.0], [120.0, 300.0], [60.0, 120.0]],
        },
        TipoParametrico::Chuveiro { de_parede } => {
            if *de_parede {
                [[180.0, 300.0], [350.0, 450.0], [80.0, 200.0]]
            } else {
                [[180.0, 320.0], [180.0, 320.0], [80.0, 200.0]]
            }
        }
        TipoParametrico::BoxDeVidro { de_canto } => {
            if *de_canto {
                [[700.0, 1100.0], [700.0, 1100.0], [1500.0, 2300.0]]
            } else {
                [[600.0, 1500.0], [20.0, 100.0], [1500.0, 2300.0]]
            }
        }
        TipoParametrico::Banheira { de_embutir } => {
            if *de_embutir {
                [[1200.0, 1800.0], [600.0, 900.0], [380.0, 500.0]]
            } else {
                [[1400.0, 2000.0], [600.0, 900.0], [450.0, 700.0]]
            }
        }
    }
}

/// Números de bocas aceitos pelo tipo (vazio para tipos sem bocas).
pub fn bocas_aceitas(tipo: &TipoParametrico) -> &'static [u8] {
    match tipo {
        TipoParametrico::Fogao { .. } => &[4, 5, 6],
        TipoParametrico::Cooktop { .. } => &[2, 4, 5],
        _ => &[],
    }
}

/// Folga de nicho que não é aplicável ao eixo (Z do fogão e do cooktop, Z da coifa, Z da lavadora de
/// tampa e do tanque): a folga guardada ali é ignorada e a tela mostra "livre".
pub fn folga_aplicavel(tipo: &TipoParametrico) -> [bool; 3] {
    match tipo {
        TipoParametrico::Fogao { .. }
        | TipoParametrico::Cooktop { .. }
        | TipoParametrico::Coifa { .. }
        // A lavadora de tampa abre por cima: a altura não tem folga; o tanque, também.
        | TipoParametrico::Lavadora {
            abertura: AberturaDaLavadora::Superior,
        }
        | TipoParametrico::Tanque { .. }
        // A bacia tem folga de lado e à frente, e a altura não tem folga.
        | TipoParametrico::Bacia { .. } => [true, true, false],
        _ => [true, true, true],
    }
}

/// Folga aceita em cada eixo, em mm (finita e dentro desta faixa). A máxima é 600 mm porque a bacia
/// pede 600 mm à frente (PR 7); as outras folgas ficam bem abaixo disso.
pub const FOLGA_MINIMA_MM: f64 = -200.0;
pub const FOLGA_MAXIMA_MM: f64 = 600.0;

/// O que está errado numa receita (ver [`ObjetoParametrico::defeito`]).
#[derive(Clone, Debug, PartialEq)]
pub enum DefeitoParametrico {
    /// Um número que não é finito (campo: `medida_mm`, `folga_mm`).
    NaoFinito { campo: &'static str },
    /// Medida ou folga fora da faixa do tipo.
    ForaDaFaixa {
        campo: &'static str,
        minimo: f64,
        maximo: f64,
    },
    /// Número de bocas que o tipo não tem.
    BocasNaoAceitas { aceitas: &'static [u8] },
}

impl ObjetoParametrico {
    /// O primeiro defeito da receita, se houver: medidas finitas nos limites do tipo, folga finita
    /// em [`FOLGA_MINIMA_MM`]..=[`FOLGA_MAXIMA_MM`] e bocas aceitas.
    pub fn defeito(&self) -> Option<DefeitoParametrico> {
        if self.medida_mm.iter().any(|v| !v.is_finite()) {
            return Some(DefeitoParametrico::NaoFinito { campo: "medida_mm" });
        }
        if self.folga_mm.iter().any(|v| !v.is_finite()) {
            return Some(DefeitoParametrico::NaoFinito { campo: "folga_mm" });
        }
        let limites = limites_do_tipo(&self.tipo);
        for (eixo, [minimo, maximo]) in limites.iter().enumerate() {
            let v = self.medida_mm[eixo];
            if v < *minimo || v > *maximo {
                return Some(DefeitoParametrico::ForaDaFaixa {
                    campo: "medida_mm",
                    minimo: *minimo,
                    maximo: *maximo,
                });
            }
        }
        for v in &self.folga_mm {
            if *v < FOLGA_MINIMA_MM || *v > FOLGA_MAXIMA_MM {
                return Some(DefeitoParametrico::ForaDaFaixa {
                    campo: "folga_mm",
                    minimo: FOLGA_MINIMA_MM,
                    maximo: FOLGA_MAXIMA_MM,
                });
            }
        }
        let aceitas = bocas_aceitas(&self.tipo);
        let bocas = match self.tipo {
            TipoParametrico::Fogao { bocas } | TipoParametrico::Cooktop { bocas, .. } => {
                Some(bocas)
            }
            _ => None,
        };
        if let Some(bocas) = bocas
            && !aceitas.contains(&bocas)
        {
            return Some(DefeitoParametrico::BocasNaoAceitas { aceitas });
        }
        None
    }

    /// Verdadeiro quando a receita não tem defeito (ver [`ObjetoParametrico::defeito`]).
    pub fn e_valida(&self) -> bool {
        self.defeito().is_none()
    }
}

/// Captura genérica de um valor JSON, para ler a receita com tolerância: receita que não se
/// entende (tipo de uma versão futura, valor fora do formato) vira `None` e o objeto segue como
/// decoração, sem impedir o projeto de abrir. Não usa `serde_json` (o `modelo` não depende dele).
#[derive(Deserialize)]
#[serde(untagged)]
enum Bruto {
    Nulo(()),
    Logico(bool),
    Numero(f64),
    Texto(String),
    Lista(Vec<Bruto>),
    Mapa(BTreeMap<String, Bruto>),
}

impl Bruto {
    fn texto(&self) -> Option<&str> {
        match self {
            Bruto::Texto(t) => Some(t),
            _ => None,
        }
    }

    fn numero(&self) -> Option<f64> {
        match self {
            Bruto::Numero(n) => Some(*n),
            _ => None,
        }
    }

    fn trio(&self) -> Option<[f64; 3]> {
        match self {
            Bruto::Lista(v) if v.len() == 3 => {
                Some([v[0].numero()?, v[1].numero()?, v[2].numero()?])
            }
            _ => None,
        }
    }
}

/// Lê a receita de um `Bruto`; `None` se não é uma receita que este programa entende.
fn receita_de_bruto(bruto: &Bruto) -> Option<ObjetoParametrico> {
    let Bruto::Mapa(m) = bruto else {
        return None;
    };
    let Bruto::Mapa(t) = m.get("tipo")? else {
        return None;
    };
    let tipo = match t.get("tipo")?.texto()? {
        "geladeira" => TipoParametrico::Geladeira {
            portas: match t.get("portas")?.texto()? {
                "uma" => PortasDaGeladeira::Uma,
                "duplex" => PortasDaGeladeira::Duplex,
                "inversa" => PortasDaGeladeira::Inversa,
                "lado_a_lado" => PortasDaGeladeira::LadoALado,
                _ => return None,
            },
        },
        "fogao" => TipoParametrico::Fogao {
            bocas: bocas_de(t.get("bocas")?)?,
        },
        "cooktop" => TipoParametrico::Cooktop {
            bocas: bocas_de(t.get("bocas")?)?,
            inducao: match t.get("inducao")? {
                Bruto::Logico(b) => *b,
                _ => return None,
            },
        },
        "forno" => TipoParametrico::Forno,
        "micro_ondas" => TipoParametrico::MicroOndas,
        "coifa" => TipoParametrico::Coifa {
            ilha: match t.get("ilha")? {
                Bruto::Logico(b) => *b,
                _ => return None,
            },
        },
        "lava_loucas" => TipoParametrico::LavaLoucas,
        "lavadora" => TipoParametrico::Lavadora {
            abertura: match t.get("abertura")?.texto()? {
                "frontal" => AberturaDaLavadora::Frontal,
                "superior" => AberturaDaLavadora::Superior,
                _ => return None,
            },
        },
        "secadora" => TipoParametrico::Secadora,
        "tanque" => TipoParametrico::Tanque {
            com_coluna: logico(t.get("com_coluna")?)?,
        },
        "televisor" => TipoParametrico::Televisor {
            com_pe: logico(t.get("com_pe")?)?,
        },
        "ar_condicionado" => TipoParametrico::ArCondicionado,
        "bacia" => TipoParametrico::Bacia {
            com_caixa: logico(t.get("com_caixa")?)?,
        },
        "cuba_de_banheiro" => TipoParametrico::CubaDeBanheiro {
            forma: match t.get("forma")?.texto()? {
                "apoio_redonda" => FormaDaCuba::ApoioRedonda,
                "apoio_retangular" => FormaDaCuba::ApoioRetangular,
                "embutir" => FormaDaCuba::Embutir,
                _ => return None,
            },
        },
        "lavatorio" => TipoParametrico::Lavatorio {
            com_coluna: logico(t.get("com_coluna")?)?,
        },
        "pia_de_cozinha" => TipoParametrico::PiaDeCozinha {
            duas_cubas: logico(t.get("duas_cubas")?)?,
        },
        "torneira" => TipoParametrico::Torneira {
            montagem: match t.get("montagem")?.texto()? {
                "bancada_baixa" => MontagemDaTorneira::BancadaBaixa,
                "bancada_alta" => MontagemDaTorneira::BancadaAlta,
                "parede" => MontagemDaTorneira::Parede,
                _ => return None,
            },
        },
        "chuveiro" => TipoParametrico::Chuveiro {
            de_parede: logico(t.get("de_parede")?)?,
        },
        "box_de_vidro" => TipoParametrico::BoxDeVidro {
            de_canto: logico(t.get("de_canto")?)?,
        },
        "banheira" => TipoParametrico::Banheira {
            de_embutir: logico(t.get("de_embutir")?)?,
        },
        _ => return None,
    };
    let acabamento = match m.get("acabamento")?.texto()? {
        "inox" => AcabamentoDoObjeto::Inox,
        "branco" => AcabamentoDoObjeto::Branco,
        "preto" => AcabamentoDoObjeto::Preto,
        "cromado" => AcabamentoDoObjeto::Cromado,
        _ => return None,
    };
    let receita = ObjetoParametrico {
        tipo,
        medida_mm: m.get("medida_mm")?.trio()?,
        folga_mm: m.get("folga_mm")?.trio()?,
        acabamento,
    };
    receita.e_valida().then_some(receita)
}

/// Um valor lógico (`true` ou `false` no JSON); outra coisa não se entende.
fn logico(bruto: &Bruto) -> Option<bool> {
    match bruto {
        Bruto::Logico(b) => Some(*b),
        _ => None,
    }
}

/// Bocas como número inteiro de 0 a 255 (o defeito de faixa e de conjunto é pego pela validação).
fn bocas_de(bruto: &Bruto) -> Option<u8> {
    let n = bruto.numero()?;
    if n.fract() == 0.0 && (0.0..=255.0).contains(&n) {
        Some(n as u8)
    } else {
        None
    }
}

/// Leitura tolerante do campo `credito`: o que não tem os seis textos vira `None`, nunca erro. Texto
/// acima de [`LIMITE_TEXTO_DO_CREDITO`] é cortado, e caractere de controle sai. Dado de fora.
fn ler_credito<'de, D>(d: D) -> Result<Option<CreditoDoObjeto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let bruto = Option::<Bruto>::deserialize(d)?;
    Ok(bruto.as_ref().and_then(credito_de_bruto))
}

/// Caractere que não pode aparecer num texto de crédito: controle, marca de direção (bidi), largura zero,
/// separador de linha e de parágrafo, ou marca de formatação invisível. Some na leitura e é recusado no
/// manifesto do acervo (ver `caractere_de_formatacao_invisivel` no `acervo`).
pub fn caractere_proibido_no_credito(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Leitura tolerante do crédito: campo que falta ou não é texto vira vazio. `None` só quando não sobra
/// autor, título nem url. Texto demais é cortado (a url, não: acima do teto vira vazia e não vira link).
fn credito_de_bruto(bruto: &Bruto) -> Option<CreditoDoObjeto> {
    let Bruto::Mapa(mapa) = bruto else {
        return None;
    };
    let texto = |chave: &str, limite: usize| -> String {
        match mapa.get(chave) {
            Some(Bruto::Texto(t)) => {
                let limpo: String = t
                    .chars()
                    .filter(|c| !caractere_proibido_no_credito(*c))
                    .collect();
                if chave == "url" && limpo.chars().count() > limite {
                    String::new()
                } else {
                    limpo.chars().take(limite).collect()
                }
            }
            _ => String::new(),
        }
    };
    let titulo = texto("titulo", LIMITE_TEXTO_DO_CREDITO);
    let autor = texto("autor", LIMITE_TEXTO_DO_CREDITO);
    let url = texto("url", LIMITE_URL_DO_CREDITO);
    if titulo.trim().is_empty() && autor.trim().is_empty() && url.trim().is_empty() {
        return None;
    }
    let aviso = texto("aviso", LIMITE_AVISO_DO_CREDITO);
    Some(CreditoDoObjeto {
        titulo,
        autor,
        url,
        licenca: texto("licenca", LIMITE_TEXTO_DO_CREDITO),
        alterado: texto("alterado", LIMITE_ALTERADO_DO_CREDITO),
        fonte: texto("fonte", LIMITE_TEXTO_DO_CREDITO),
        aviso: (!aviso.trim().is_empty()).then_some(aviso),
    })
}

/// Lê um crédito guardado como JSON fora do projeto (o `item.json` da biblioteca leva o crédito assim). Passa
/// pelos mesmos filtros da leitura do crédito no projeto: texto cortado, caractere proibido sai, url acima do teto
/// vira vazia. `None` quando o valor não é um crédito (ou não tem autor, título nem url).
pub fn credito_de_valor(valor: &serde_json::Value) -> Option<CreditoDoObjeto> {
    let bruto = Bruto::deserialize(valor).ok()?;
    credito_de_bruto(&bruto)
}

/// Leitura tolerante do campo `parametrico`: o que não se entende vira `None`, nunca erro.
fn ler_parametrico<'de, D>(d: D) -> Result<Option<ObjetoParametrico>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let bruto = Option::<Bruto>::deserialize(d)?;
    Ok(bruto.as_ref().and_then(receita_de_bruto))
}
