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
//! | `projeto.json` | O projeto sem a tabela `desenhos` |
//! | `desenhos/<id>.json` | Um por desenho 2D |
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
//!
//! # Abrir
//!
//! Nada é extraído para o disco e tudo respeita [`Limites`] (tamanho por entrada, total e
//! quantidade de entradas). Os tamanhos do cabeçalho do ZIP não são confiáveis: vale o que
//! de fato sai da descompressão (proteção contra bomba de descompressão). O CRC de cada
//! entrada é conferido ao ler. São recusados, com erro tipado ([`ErroPacote`]): arquivo que
//! não é ZIP, truncado ou com byte trocado, nomes perigosos (`..`, absolutos, barra
//! invertida), nomes repetidos, entradas sobrepostas, diretórios, links simbólicos, entradas
//! cifradas e métodos de compressão que o formato não usa.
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
//! São dois arquivos: `.trava` (JSON legível, nunca mantido aberto) e `.trava.viva`, com
//! bloqueio exclusivo do sistema enquanto a sessão vive. O estado do dono é [`Vida`]; a
//! idade do sinal de vida é medida pelo relógio do servidor de arquivos ([`IdadeDoSinal`]).
//!
//! # Versão do formato
//!
//! O manifesto guarda a versão ([`modelo::VERSAO_FORMATO`] ao gravar). Versões antigas são
//! convertidas ao abrir ([`conversao::CONVERSOES`]); versão mais nova que a do programa é
//! recusada ([`ErroPacote::VersaoMaisNova`]). Um arquivo real de cada versão fica guardado em
//! `tests/dados/` (`exemplo-v1.axarq`) e nunca é regravado.
//!
//! # Recursos
//!
//! Cada recurso fica em `recursos/<hash>.<ext>`, com `hash` = SHA-256 do conteúdo em
//! hexadecimal minúsculo ([`hash_sha256`]). [`Documento::adicionar_recurso`] calcula o hash e
//! devolve o `modelo::Recurso` para o chamador inserir na tabela `recursos` por transação; o
//! mesmo conteúdo é um recurso só. Ao abrir, o hash do conteúdo precisa bater com o nome
//! ([`ErroPacote::RecursoCorrompido`]); recurso que a tabela cita e falta no arquivo não
//! impede abrir ([`Aviso::RecursosAusentes`]); recurso que nenhuma linha cita é ignorado e
//! não é regravado. Um recurso adicionado e ainda não gravado também é guardado em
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
#![forbid(unsafe_code)]

mod ambiente;
mod conteiner_zip;
pub mod conversao;
mod crc32;
mod data;
mod disco;
mod documento;
mod erro;
mod pacote;
mod recuperacao;
mod recursos;
mod trava;

pub use ambiente::{Identidade, Relogio, RelogioSistema};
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
pub use pacote::{
    Conteiner, Destino, Entrada, EntradasLidas, Limites, Manifesto, NOME_FORMATO, NOME_MANIFESTO,
    NOME_MINIATURA, NOME_PROJETO, Origem, PASTA_DESENHOS, PASTA_RECURSOS, Pacote, montar_entradas,
    validar_nome,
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
