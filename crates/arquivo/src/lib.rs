//! Arquivo do projeto do Axiordos Arq: gravar e abrir o pacote, salvamento automático
//! (recuperação), trava de edição e conversão entre versões do formato.
//!
//! Especificação: `docs/especificacoes/2026-12-04-modelo-do-projeto.md`, seção "Arquivo do
//! projeto".
//!
//! # Formato
//!
//! Um arquivo ZIP comum (extensão provisória [`EXTENSAO`], `.axarq`) que qualquer
//! ferramenta abre (`unzip`, Python, Node). Entradas, nesta ordem:
//!
//! | Entrada | Conteúdo |
//! | --- | --- |
//! | `manifesto.json` | [`Manifesto`]: formato, versão do formato, versão do programa, datas, identificadores |
//! | `projeto.json` | O projeto sem a tabela `desenhos` e sem a geometria dos modelos livres |
//! | `desenhos/<id>.json` | Um por desenho 2D |
//! | `modelos_livres/<id>.json` | A geometria de cada modelo livre (o objeto fica no `projeto.json`) |
//! | `miniatura.png` | Opcional |
//! | `recursos/<hash>.<ext>` | Texturas e malhas, uma vez só cada (ver "Recursos") |
//!
//! O JSON é indentado e vai com deflate; imagens e `.glb` vão sem compressão. A saída é
//! **determinística**: o mesmo projeto e o mesmo manifesto dão os mesmos bytes (data fixa,
//! sem campos variáveis, sem criptografia, nomes em UTF-8; ver [`ConteinerZip`]).
//!
//! # Camadas
//!
//! - [`Pacote`] ⇄ lista de [`Entrada`]s (nome → bytes): funções puras, em memória
//!   ([`Pacote::para_entradas`], [`Pacote::de_entradas`]). Versões antigas são convertidas
//!   em cadeia sobre o JSON ([`conversao`]) antes de o modelo ler.
//! - [`Conteiner`]: junta as entradas num arquivo só, lendo de [`Origem`] e escrevendo em
//!   [`Destino`] (com busca: o ZIP guarda o diretório no fim). [`ConteinerZip`] é o do
//!   produto, em [`Configuracao::padrao`]; os testes injetam outros.
//! - [`Documento`]: o projeto aberto, com trava ([`TravaAlheia`], [`Aviso`]), gravação sem
//!   risco ([`PassoGravacao`]), recuperação ([`SituacaoRecuperacao`]) e recursos.
//! - [`Armazenamento`] ([`armazenamento`]): onde o documento local guarda os bytes (memória,
//!   pasta, OPFS do iPad); nomes planos, sem trava. [`DocumentoLocal`] (módulo `local`) usa o trait
//!   com o mesmo formato do `.axarq` e do diário de recuperação, sem `std::fs` nem trava.
//!
//! # Abrir
//!
//! Nada é extraído para o disco e tudo respeita [`Limites`]: tamanho do **arquivo** (conferido
//! antes de o diretório central ser carregado, [`ErroPacote::ArquivoGrande`]), tamanho por
//! entrada, total, total só dos JSON ([`ErroPacote::JsonGrande`]) e quantidade de entradas. Os
//! tamanhos do cabeçalho do ZIP não são confiáveis: vale o que de fato sai da descompressão
//! (proteção contra bomba de descompressão). O CRC de cada entrada é conferido ao ler. São
//! recusados, com erro tipado ([`ErroPacote`]): arquivo que não é ZIP, truncado ou com byte
//! trocado, nomes perigosos (`..`, absolutos, barra invertida), nomes repetidos, entradas
//! sobrepostas, links simbólicos, entradas cifradas e métodos de compressão que o formato
//! não usa. **Entradas de diretório e tudo sob `__MACOSX/` são ignorados**: um `.axarq`
//! recompactado pelo Windows ou pelo macOS continua abrindo.
//!
//! # Gravar sem risco
//!
//! Temporário na mesma pasta, sincronizado; relido e conferido; arquivo atual copiado para
//! `.bak` (por temporário e `rename`); troca por `rename`; recuperação nova. A trava é
//! conferida antes do temporário, antes do `.bak` e antes da troca. Falha em qualquer passo
//! antes da troca deixa o arquivo anterior intacto ([`PassoGravacao`],
//! [`Documento::salvar_como`]); falha ao iniciar a recuperação nova, depois da troca, não é
//! erro: vem como [`Aviso::RecuperacaoSemProtecao`].
//!
//! **Conferência do definitivo.** Antes de o `.bak` tocar em qualquer coisa e de novo logo
//! antes do `rename`, o manifesto do arquivo que está no lugar é lido e o `id_gravacao` tem
//! de ser o da gravação que este documento abriu ou gravou por último; senão a gravação é
//! recusada com [`Erro::ArquivoMudouPorFora`] (nada do que chegou por fora é substituído).
//! Arquivo apagado por fora é recriado, com [`Aviso::ArquivoRecriado`]. **A trava só vale
//! onde todos os editores enxergam os mesmos bloqueios e a mesma pasta (pasta compartilhada
//! de rede, mesma máquina). Em pasta sincronizada (OneDrive e parecidos) a trava não
//! funciona entre máquinas; ali a proteção é só esta conferência**, que pega a troca que já
//! chegou à máquina mas não a que ainda não sincronizou.
//!
//! **Janela do `rename`.** Entre a última conferência e o `rename` há uma janela de
//! microssegundos: a biblioteca padrão não tem "trocar se o arquivo ainda for este". Uma
//! sincronização ou outra gravação que chegar exatamente nesse intervalo é substituída. Se o
//! `rename` devolve erro mas o definitivo já é a gravação nova (servidor de rede que fez a
//! troca e perdeu a resposta), a gravação vale.
//!
//! **Novas tentativas.** `rename`, remoção e abertura de arquivo que falham por motivo que
//! costuma passar (acesso negado no Windows, violação de compartilhamento ou de bloqueio,
//! erro momentâneo da rede: códigos 32, 33, 59, 64, 121, 170, 303 e 1224 do Windows) são repetidos por até
//! [`Configuracao::tempo_de_novas_tentativas`] (padrão 3 s; zero desliga).
//!
//! # Recuperação (salvamento automático)
//!
//! Cada registro **efetivamente aplicado** ao projeto (transação, desfazer, refazer; ver
//! [`modelo::Historico`]) é entregue a [`Documento::registrar`] e acrescentado ao arquivo de
//! recuperação ao lado do projeto (ou na pasta configurada, com o caminho do projeto no
//! nome). Depois de uma queda, abrir devolve [`Abertura::Recuperacao`]: um
//! [`RecuperacaoPendente`] que só vira projeto editável ([`Aberto`]) depois de
//! [`aplicar`](RecuperacaoPendente::aplicar) (reproduz o estado final) ou
//! [`descartar`](RecuperacaoPendente::descartar). Cada arquivo de recuperação leva o
//! identificador da sessão que o escreve: ninguém apaga, move ou substitui o de outra
//! sessão. O projeto ainda sem arquivo tem a recuperação em pasta própria
//! ([`Configuracao::pasta_de_recuperacao_sem_arquivo`], [`listar_recuperacoes_sem_arquivo`])
//! e fica bloqueado enquanto a janela vive.
//!
//! # Trava
//!
//! Um arquivo de trava ao lado do projeto avisa que outra pessoa está com ele aberto
//! ([`Abertura::Travado`], [`Documento::assumir_trava`], [`Documento::abrir_somente_leitura`]).
//! Cada sessão tem o seu **arquivo de vida** (`<arquivo>.trava.viva.<id_sessao>`), criado e
//! bloqueado (bloqueio exclusivo do sistema) **antes** de escrever o `.trava`, que guarda o
//! `id_sessao` e é o que o outro lado lê (JSON legível, nunca mantido aberto). O estado do
//! dono é [`Vida`]: `Viva`, `Morta` ou `Desconhecida` (arquivo de vida inexistente ou erro).
//! Só `Morta` **na mesma máquina** é assumida sozinha; o resto, o usuário decide. O dono
//! renova a trava a cada minuto no próprio arquivo (data de modificação, com a hora do
//! servidor de arquivos, [`IdadeDoSinal`]), conferindo o `id_sessao`: quem perdeu a trava
//! descobre ([`Erro::TravaPerdida`]) e não a recoloca por cima da de quem assumiu. Quem fica
//! com a recuperação pendente também precisa renovar ([`RecuperacaoPendente::renovar_trava`]).
//! A abertura apaga, de passagem, o que sobrou de quedas (`.trava.<hex>.{tmp,antiga,sonda}`,
//! arquivos de vida de sessões que se foram há mais de um dia, temporários de gravação e de
//! recuperação e os temporários antigos dentro da pasta `<recuperação>.recursos/`; essa pasta
//! em si não é apagada na abertura). Detalhes, inclusive a janela que resta na tomada, no módulo
//! `trava`.
//!
//! # Versão do formato
//!
//! O manifesto guarda a versão ([`modelo::VERSAO_FORMATO`] ao gravar). Versões antigas são
//! convertidas ao abrir ([`conversao::CONVERSOES`]); versão mais nova que a do programa é
//! recusada ([`ErroPacote::VersaoMaisNova`]). Um arquivo real de cada versão fica guardado em
//! `tests/dados/` (`exemplo-v1.axarq` até `exemplo-v27.axarq`) e nunca é regravado. A conversão
//! 1 → 2 acrescenta os objetos de construção do Modo Arquitetura; a 2 → 3 troca o `conteudo`
//! (texto opaco) do desenho 2D pelo `documento` do CAD 2D, guardando o texto antigo, se havia,
//! em `legado_texto`; a 3 → 4 acrescenta as tabelas de vistas nomeadas e de pranchas (vazias);
//! a 4 → 5 (a "conversão do sem fundo, do pistão e da folga de encaixe", `Fundo::SemFundo`, o
//! `pistao` da frente e a `folga_de_encaixe` do padrão) só sobe a versão, porque tudo o que a
//! versão 5 acrescenta é aditivo; a 5 → 6 põe a lista `trechos` nas receitas dos móveis (a
//! caixa, o interior e as frentes de antes viram o trecho A), no projeto e nas alterações do
//! diário (`meta` e `moveis`). A 22 → 23 (modelo livre, etapa 1B) só sobe a versão: a tabela
//! `modelos_livres` é nova e ausente nos arquivos antigos. Um arquivo da versão 1 passa por todas elas. Um arquivo de
//! versão mais nova que a do programa (por exemplo, a 6 aberta por quem só conhece até a 5) é
//! recusado com o aviso de versão mais nova, sem tocar no arquivo.
//!
//! # Recursos
//!
//! Cada recurso fica em `recursos/<hash>.<ext>`, com `hash` = SHA-256 do conteúdo em
//! hexadecimal minúsculo ([`hash_sha256`]). [`Documento::adicionar_recurso`] calcula o hash e
//! devolve o `modelo::Recurso` para o chamador inserir na tabela `recursos` por transação; o
//! mesmo conteúdo é um recurso só. Ao abrir, o hash do conteúdo é conferido contra o nome.
//! Recurso cujo conteúdo não confere, ou que não se lê até o fim (erro de CRC no ZIP),
//! **não impede abrir**: vem como [`Aviso::RecursosCorrompidos`] (distinto de ausente), não é
//! carregado e não é regravado. Recurso que a tabela cita e falta no arquivo também não
//! impede abrir ([`Aviso::RecursosAusentes`]); recurso que nenhuma linha cita é ignorado e
//! não é regravado. Só o JSON (manifesto, projeto, desenhos) corrompido continua sendo erro.
//! [`Documento::adicionar_recurso`] recusa o que faria o pacote passar do limite total
//! ([`Erro::RecursoPassaDoTotal`]), em vez de aceitar e deixar nenhuma gravação mais caber.
//! Um recurso adicionado e ainda não gravado também é guardado em
//! `<recuperação>.recursos/`, e [`RecuperacaoPendente::aplicar`] o traz de volta depois de uma
//! queda (hash conferido). Limitação: todos os recursos ficam em memória enquanto o projeto está
//! aberto, e a gravação regrava todos (sem cópia crua do arquivo anterior).
//!
//! Erros e situações são tipos com dados ([`Erro`], [`ErroPacote`]): a interface escreve o
//! texto.
//!
//! **JSON e `f64`:** a dependência `serde_json` do espaço de trabalho tem a *feature*
//! `float_roundtrip`, necessária para todo `f64` voltar igual (ver `modelo`).
//!
//! **Dependências do ZIP:** `zip` só com deflate em Rust puro (`zlib-rs`) e `sha2` sem
//! recursos extras. O pacote em si não tem `unsafe` (`forbid`); as bibliotecas de
//! compressão e de SHA-256 podem ter.
//!
//! # Limitações conhecidas
//!
//! - **Sessão de rede caída (SMB).** Depois de suspensão do computador ou queda da rede, o
//!   bloqueio de vida segurado por uma sessão pode já ter sido perdido no servidor sem que o
//!   programa saiba; outra máquina vê o dono como morto. A sessão antiga só descobre na
//!   próxima conferência ou renovação ([`Erro::TravaPerdida`]); até lá, o que ela salvar pode
//!   pisar no trabalho de quem assumiu (a conferência do `id_gravacao` do definitivo pega
//!   a maior parte). O herdeiro de uma recuperação na rede também pode falhar ao trocar um
//!   arquivo de recuperação que a sessão antiga ainda segura aberto, até ela perceber a perda.
//! - **NAS que aceita qualquer bloqueio** faz um dono vivo parecer morto, e **`COMPUTERNAME`
//!   repetido** (clones de máquina, servidor de terminal) faz outra máquina parecer a mesma:
//!   nos dois casos a tomada automática pode acontecer sobre trava de dono vivo. Servidor de
//!   terminal (vários usuários na mesma máquina) é tratado como mesma máquina de propósito,
//!   e a prova de vida é o bloqueio de cada sessão.
//! - **Cópia do `.bak` no Windows.** `fs::copy` preserva a data de modificação da origem; o
//!   temporário do `.bak` nasce "velho" para a limpeza de 24 h. Só atrapalha se a queda
//!   acontece no meio da cópia e a limpeza roda logo em seguida em outra sessão.
//! - **Nome da recuperação na pasta própria.** O nome depende do caminho canônico, calculado
//!   uma vez ao abrir ou ao "salvar como". No Windows o caminho é comparado em minúsculas
//!   (`to_lowercase`), que em casos raros difere da regra do NTFS (maiúsculas de alguns
//!   alfabetos): dois nomes que o NTFS trata como iguais podem dar arquivos de recuperação
//!   diferentes.
//! - Janela do `rename` e da tomada da trava: ver "Gravar sem risco" e o módulo `trava`.
//! - Nada disto foi verificado em Windows, SMB, NAS ou OneDrive reais (só a compilação para
//!   o alvo Windows e a simulação em Linux).
#![forbid(unsafe_code)]

mod ambiente;
pub mod armazenamento;
mod conteiner_zip;
pub mod conversao;
mod crc32;
mod data;
mod disco;
mod documento;
mod erro;
mod local;
mod pacote;
mod recuperacao;
mod recursos;
mod trava;

pub use ambiente::{Identidade, Relogio, RelogioSistema};
#[cfg(not(target_family = "wasm"))]
pub use armazenamento::ArmazenamentoPasta;
pub use armazenamento::{
    Armazenamento, ArmazenamentoMemoria, OperacaoArmazenamento, validar_nome_local,
};
pub use conteiner_zip::ConteinerZip;
pub use crc32::crc32;
pub use data::{DataHora, ErroData};
pub use documento::{
    Aberto, Abertura, Configuracao, Documento, EXTENSAO, FalhaAoRecuperar, Protecao,
    RecuperacaoPendente,
};
pub use erro::{
    Erro, ErroPacote, MotivoEntradaNaoSuportada, MotivoNaoProjeto, Operacao, PassoGravacao,
};
pub use local::{
    AberturaLocal, AvisoLocal, DocumentoLocal, FalhaRecuperacao, Pronto, RecuperacaoLocal,
};
pub use pacote::{
    Conteiner, Destino, Entrada, EntradasLidas, Limites, Manifesto, NOME_FORMATO, NOME_MANIFESTO,
    NOME_MINIATURA, NOME_PROJETO, OcupacaoJson, Origem, PASTA_DESENHOS, PASTA_LAUDOS,
    PASTA_MODELOS_LIVRES, PASTA_RECURSOS, Pacote, RESERVA_DO_MANIFESTO, montar_entradas,
    ocupacao_json_com_desenho, ocupacao_json_com_modelo_livre, validar_nome,
};
pub use recuperacao::{
    FORMATO_RECUPERACAO, ListagemSemArquivo, ProblemaRecuperacao, SituacaoRecuperacao,
    VERSAO_RECUPERACAO, caminho_da_recuperacao, caminho_da_recuperacao_sem_arquivo,
    listar_recuperacoes_sem_arquivo,
};
pub use recursos::{
    MAX_EXTENSAO, TAMANHO_HASH, hash_sha256, nome_do_recurso, procurar_recurso, recurso_de_bytes,
};
pub use trava::{Aviso, DadosTrava, IdadeDoSinal, TravaAlheia, Vida, caminho_da_trava};
