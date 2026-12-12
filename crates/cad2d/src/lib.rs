//! CAD 2D: o documento do desenho e a leitura e gravação de DXF.
//!
//! - [`documento`]: os tipos do documento (definidos no `modelo`, no módulo `desenho2d`, para
//!   o `Desenho2D` do projeto usar o mesmo tipo) e as operações sobre ele: busca por nome,
//!   limites, ligações de cota, texto simples do MTEXT e os ganchos das etapas seguintes.
//! - [`dxf`]: leitura (R12 a R2018) e gravação (R2000) de DXF em texto, sobre bytes.
//! - [`auditoria`]: `auditar` (só olha) e `consertar` (referências que não fecham).
//! - [`fonte`]: a fonte do texto (Liberation Sans embutida): avanço, caixa e contorno das letras.
//! - [`indice`]: o índice `Id` → posição das entidades (busca em tempo constante, montado uma
//!   vez) e a contagem de quem usa cada bloco `*D`.
//! - [`selecao`]: seleção por clique (mira, ciclo de cliques repetidos), por janela e por
//!   cruzamento, sobre as primitivas da exibição; respeita as camadas (travada, desligada,
//!   congelada) e nunca muda o documento.
//! - [`edicao`]: o núcleo de edição sobre o documento: alças, mover alça, apagar, texto da cota,
//!   camadas e escala dos tipos de linha, e o registro no desfazer do `modelo` (sem tela e sem
//!   pilha de desfazer própria).
//! - [`vistas`]: planta, elevação, corte e detalhe de móvel **gerados do modelo** (`Projeto`),
//!   com cotas automáticas ligadas aos objetos; nunca gravados no arquivo do projeto.
//! - [`prancha`]: a prancha do projeto montada com as vistas geradas do modelo atual na escala de
//!   cada vista, o desenho livre da vista, a moldura e o carimbo (etapa 6A), com cache por vista
//!   e por versão do modelo.
//! - [`penas`]: tabelas de penas (cor, espessura e intensidade de saída por cor ACI, estilo `.ctb`), as
//!   três prontas, a resolução pelo nome da prancha e o leitor de `.ctb` do AutoCAD (etapa 6B, parte
//!   1); o PDF ([`saida`]) as usa.
//! - [`saida`]: a prancha montada em PDF vetorial, no tamanho exato da folha, com as penas da
//!   tabela de penas, camadas do desenho como camadas do PDF e texto buscável (etapa 6B, parte 2).
//! - [`captura`]: captura de pontos (seção 6): 15 tipos, raio em pixels, regra de escolha, camadas,
//!   blocos, passe digitado, modos de entrada (ortogonal, polar, grade, passo) e a estrutura do
//!   rastreio (F11), sobre um índice espacial; nunca muda o documento.
//! - [`coordenadas`]: coordenadas digitadas (seção 7): `100,50`, `@20,0`, `@50<30`, `#100,50` e
//!   distância direta, com erros tipados em português.
//! - [`setas`]: os 19 blocos de seta do AutoCAD e os nomes das setas.
//! - [`comandos`]: os comandos de desenho e edição (etapa 5B), cada um uma função pura sobre o
//!   documento que devolve um `ResultadoEdicao`: linha, polilinha, círculo, arco, retângulo,
//!   texto, MTEXT, ponto, cota, hachura; mover, copiar, girar, escalar, espelhar, arranjos,
//!   deslocar, aparar, estender, concordar, chanfrar, esticar, quebrar, alongar, unir, explodir,
//!   apagar, ordem de desenho e propriedades. O enum `Comando`, os pedidos da linha de comando
//!   (opções entre `[ ]`, valor atual entre `< >`) e a `MemoriaDosComandos` ficam para a 5C ligar
//!   à tela; cada comando é um passo de desfazer. Sem tela, sem GPU.
//! - [`cotas`]: cotas lineares e alinhadas (número, posição do texto, setas, bloco `*D`) e os
//!   ganchos reais ([`GanchosCotas`]) que `gravar_dxf_com` usa para redesenhar.
//!
//! O pacote não usa o sistema de arquivos além dos utilitários de caminho de [`dxf`], e compila
//! para `wasm32-unknown-unknown`.
#![forbid(unsafe_code)]

pub mod auditoria;
pub mod caderno;
pub mod captura;
mod codificacao;
pub mod comandos;
pub mod coordenadas;
pub mod cotas;
pub mod documento;
pub mod dxf;
pub mod edicao;
pub mod exibicao;
pub mod fonte;
pub mod indice;
pub mod penas;
pub mod prancha;
pub mod saida;
pub mod selecao;
pub mod setas;
pub mod vistas;

pub use cotas::{GanchosCotas, gravar_dxf_com_cotas};
pub use dxf::{
    ErroDxf, Gravacao, Leitura, OpcoesLeitura, Sobrescrever, gravar_dxf, gravar_dxf_arquivo,
    gravar_dxf_arquivo_com, gravar_dxf_com, ler_dxf, ler_dxf_com,
};
