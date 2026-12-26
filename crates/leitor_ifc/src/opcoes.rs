//! Limites e escolhas da leitura. Os padrões são os do produto (ver `docs/leitor-ifc-etapa0.md`).

use std::time::Duration;

/// Tamanho máximo do arquivo em disco: 1 GiB.
pub const TAMANHO_MAXIMO_ARQUIVO: u64 = 1024 * 1024 * 1024;
/// Tamanho máximo do conteúdo descompactado de um `.ifczip`: 1 GiB.
pub const TAMANHO_MAXIMO_DESCOMPACTADO: u64 = 1024 * 1024 * 1024;
/// Tempo máximo da leitura depois que o arquivo está na memória.
pub const TEMPO_MAXIMO: Duration = Duration::from_secs(120);
/// Leituras ao mesmo tempo no processo (contando as que ficaram soltas depois de um tempo esgotado).
pub const LEITURAS_SIMULTANEAS_MAXIMAS: usize = 1;
/// Máximo de entidades (registros `#n=...`) num modelo: 20 milhões.
pub const ENTIDADES_MAXIMAS: usize = 20_000_000;
/// Máximo de níveis de referência encadeada (nosso limite, além dos da biblioteca).
pub const PROFUNDIDADE_MAXIMA_REFERENCIAS: u32 = 64;
/// Triângulos de um objeto: 2 milhões. Acima disso o objeto sai da malha e vira falha dele no
/// relatório (o arquivo segue). O teto de memória do objeto é este número vezes
/// [`BYTES_POR_TRIANGULO_CONTA`] (504 MB) de saída na contabilidade da biblioteca (ver
/// [`Opcoes::triangulos_maximos_por_objeto`]).
pub const TRIANGULOS_MAXIMOS_POR_OBJETO: u64 = 2_000_000;
/// Bytes que as malhas do modelo inteiro podem ocupar: 800 MB. Conta os bytes que ficam guardados
/// (posições, normais e índices de cada `MalhaLida`), não triângulos: um triângulo ocupa de 13 a 84
/// bytes conforme os vértices são compartilhados. Passou disso, a geometria para e a leitura falha
/// com `LimiteExcedido` (ver `docs/leitor-ifc-etapa0.md`).
pub const BYTES_MAXIMOS_MALHAS: u64 = 800 * 1024 * 1024;
/// Bytes que a biblioteca conta na saída (`output_bytes`) de um objeto por triângulo montado. É um
/// teto conservador, o maior caso medido: 252 bytes por triângulo com um único item mapeado
/// (N = 1), 3 vezes os 84 que a malha guarda por triângulo sem compartilhar vértices. Medido na
/// revisão 2: 168 bytes num faceset direto (de 20 a 20.000 triângulos) e 168 a 185 num mapeado com
/// vários itens (`docs/leitor-ifc-etapa0.md`, §16). Por isso, num faceset direto ou num mapeado com
/// vários itens, o teto de triângulos por objeto pega antes do de memória, entre 2 e ~3 milhões.
pub const BYTES_POR_TRIANGULO_CONTA: u64 = 252;
/// Orçamento de trabalho de um objeto, em bytes copiados e vivos durante a montagem: 8 GiB. A
/// biblioteca junta os itens mapeados copiando o que já montou, então o custo cresce com o
/// quadrado do número de itens. Esse número não é memória (a memória real fica bem abaixo); é um
/// teto de tempo: 8 GiB de cópia levam uns 4 s de CPU. Passou disso, o objeto vira falha dele.
pub const TRABALHO_MAXIMO_POR_OBJETO: u64 = 8 * 1024 * 1024 * 1024;
/// Aberturas (vazios) de um mesmo elemento até as quais os vazios são aplicados: 256. Acima disso, o
/// elemento sai da malha sem os furos e o relatório avisa. O recorte de um elemento não consulta o
/// cancelamento (ver `docs/leitor-ifc-etapa0.md`, §15): com 256 aberturas, um elemento leva ~1 s;
/// com 1000, minutos. O teto limita o pior caso que o tempo máximo não consegue interromper.
pub const ABERTURAS_MAXIMAS_POR_HOSPEDEIRO: usize = 256;
/// Padrão de [`Opcoes::aplicar_vazios`] (ver a decisão em `docs/leitor-ifc-etapa0.md`).
pub const APLICAR_VAZIOS: bool = true;
/// Itens do corpo de um vão (`IfcOpeningElement`) acima dos quais o vão não é nativo (ver
/// `conversao::paredes`), e o hospedeiro sai da malha sem os vazios: o recorte da biblioteca custa
/// quase cúbico nos itens (um vão de 600 blocos levava ~6 s, e a conversão não o interrompe). Um vão
/// real tem 1 a 3 itens.
pub(crate) const ITENS_MAXIMOS_DO_VAO: usize = 32;
/// Cantos de face (a soma dos pontos de todas as faces) da malha de um vão, até os quais ela é analisada
/// (ver `conversao::furo`). A malha de furo dos projetos medidos tem no máximo 64 triângulos.
pub(crate) const CANTOS_MAXIMOS_DO_FURO: usize = 1024;
/// Bytes dos registros da malha de um vão (o item, cada citação de face e a lista de pontos, somados) até os
/// quais ela é lida. Sem isso, milhares de vãos citando a mesma lista de um milhão de pontos, ou um vão citando
/// centenas de vezes a mesma face inflada, custariam uma leitura do registro por citação.
pub(crate) const BYTES_MAXIMOS_DA_MALHA_DO_FURO: usize = 128 * 1024;
/// Aviso de memória estimada: 1,5 GiB.
pub const MEMORIA_AVISO: u64 = 1536 * 1024 * 1024;
/// Razão máxima entre o descompactado e o compactado de um `.ifczip`: 1000:1.
pub const RAZAO_COMPRESSAO_MAXIMA: u64 = 1000;

/// Opções de leitura. O [`Default`] traz os limites do produto.
#[derive(Debug, Clone, PartialEq)]
pub struct Opcoes {
    /// Tamanho máximo do arquivo, em bytes, conferido antes de ler o conteúdo.
    pub tamanho_maximo_arquivo: u64,
    /// Tamanho máximo do conteúdo descompactado de um `.ifczip`, em bytes. Vale para o tamanho
    /// **declarado** (conferido antes de descompactar) e para o **real** (conferido a cada bloco).
    pub tamanho_maximo_descompactado: u64,
    /// Tempo máximo da leitura **depois que o arquivo está na memória**: passou disso, o chamador
    /// recebe [`Erro::TempoEsgotado`] e a thread para no próximo ponto de consulta. O tempo de
    /// ler o disco (`ler_arquivo`) não entra aqui.
    pub tempo_maximo: Duration,
    /// Quantas leituras podem estar ativas ao mesmo tempo no processo (padrão 1).
    pub leituras_simultaneas_maximas: usize,
    /// Máximo de entidades, contadas pelo escaneamento rápido, antes de decodificar qualquer uma.
    pub entidades_maximas: usize,
    /// Máximo de níveis de referência encadeada (`#1` -> `#2` -> ...), conferido antes da geometria.
    pub profundidade_maxima_referencias: u32,
    /// Triângulos de um objeto. Dois limites, ambos por objeto: a memória de saída da montagem
    /// (`triangulos_maximos_por_objeto` × [`BYTES_POR_TRIANGULO_CONTA`] na contabilidade da
    /// biblioteca, que recusa no meio da montagem) e a conta de triângulos depois de montado. Um
    /// objeto que passa de qualquer dos dois **não entra na malha**: vira falha dele no relatório
    /// (com tipo, GlobalId e motivo), e o arquivo segue com os outros.
    pub triangulos_maximos_por_objeto: u64,
    /// Bytes que as malhas do modelo inteiro podem ocupar (somados os bytes guardados de cada
    /// `MalhaLida`). Passou disso, a geometria para e a leitura falha com `LimiteExcedido`
    /// (`MemoriaDasMalhas`) para o arquivo inteiro. Substitui o antigo teto de triângulos do modelo:
    /// o que pesa é a memória, e um triângulo ocupa de 13 a 84 bytes.
    pub bytes_maximos_malhas: u64,
    /// Orçamento de trabalho de um objeto na montagem (bytes copiados e vivos, contabilidade da
    /// biblioteca). Passou disso, o objeto vira falha dele, com `LimiteExcedido` (`TrabalhoPorObjeto`).
    /// Não é memória: é um teto de tempo para objetos com muitos itens mapeados (ver
    /// [`TRABALHO_MAXIMO_POR_OBJETO`]).
    pub trabalho_maximo_por_objeto: u64,
    /// Gera a malha de cada elemento de construção (a etapa 0 mede com e sem).
    pub gerar_geometria: bool,
    /// Aplica os vazios (aberturas) nas malhas, como `IfcRelVoidsElement` manda: a parede com
    /// janela sai com o furo. Desligado, a malha é a do corpo sem recortes. Com vazios, o tempo
    /// sobe (ver `docs/leitor-ifc-etapa0.md`).
    ///
    /// Contrato: com vazios ligados, os `IfcOpeningElement` **não** viram malha (o furo já está no
    /// elemento hospedeiro, e a caixa da abertura taparia o furo). A quantidade deles vai para
    /// `Relatorio::aberturas_nao_geradas`. Com vazios desligados, eles viram malha como os outros.
    pub aplicar_vazios: bool,
    /// Aberturas de um mesmo elemento até as quais os vazios são aplicados (padrão 256, ver
    /// [`ABERTURAS_MAXIMAS_POR_HOSPEDEIRO`]). Acima disso, o elemento sai da malha **sem** os
    /// vazios e o relatório avisa (`Relatorio::elementos_sem_vazios`).
    pub aberturas_maximas_por_hospedeiro: usize,
    /// Memória estimada acima da qual o relatório ganha um aviso.
    pub memoria_aviso: u64,
    /// Razão máxima de compressão do `.ifczip` (ver [`RAZAO_COMPRESSAO_MAXIMA`]).
    pub razao_compressao_maxima: u64,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            tamanho_maximo_arquivo: TAMANHO_MAXIMO_ARQUIVO,
            tamanho_maximo_descompactado: TAMANHO_MAXIMO_DESCOMPACTADO,
            tempo_maximo: TEMPO_MAXIMO,
            leituras_simultaneas_maximas: LEITURAS_SIMULTANEAS_MAXIMAS,
            entidades_maximas: ENTIDADES_MAXIMAS,
            profundidade_maxima_referencias: PROFUNDIDADE_MAXIMA_REFERENCIAS,
            triangulos_maximos_por_objeto: TRIANGULOS_MAXIMOS_POR_OBJETO,
            bytes_maximos_malhas: BYTES_MAXIMOS_MALHAS,
            trabalho_maximo_por_objeto: TRABALHO_MAXIMO_POR_OBJETO,
            gerar_geometria: false,
            aplicar_vazios: APLICAR_VAZIOS,
            aberturas_maximas_por_hospedeiro: ABERTURAS_MAXIMAS_POR_HOSPEDEIRO,
            memoria_aviso: MEMORIA_AVISO,
            razao_compressao_maxima: RAZAO_COMPRESSAO_MAXIMA,
        }
    }
}
