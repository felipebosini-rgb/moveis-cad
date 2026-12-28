//! Núcleo de chapas e ferragens.
//!
//! Especificação: `docs/especificacoes/2026-12-04-nucleo-de-chapas.md`. Funções puras, sem
//! leitura de disco e sem interface: [`gerar`] (receita e catálogo do projeto entram; chapas,
//! ferragens e usinagens saem), [`aplicar_ferragem`] (móvel livre) e [`verificar`] (projeto
//! entra, lista de achados sai). Os tipos gravados moram no pacote [`modelo`].
//!
//! # Mapa do pacote
//!
//! - [`motor`]: o motor de caixa ([`gerar`], [`chaves_previstas`]), na ordem fixa do cálculo.
//! - [`regras`]: os modelos de regra de furação. Cada um "enxerga a junção" (as duas chapas
//!   posicionadas no espaço) e devolve as usinagens; a mesma função serve ao motor e ao móvel
//!   livre. Também o desvio de colisão ([`regras::colisao`]).
//! - [`verificacao`]: as verificações de fabricação ([`verificar`], [`verificar_moveis`]).
//! - [`geometria`]: chapa posicionada no móvel com rotações de 90° exatas, caixa envolvente,
//!   faces e bordas no espaço. Útil para as verificações.
//! - [`aplicacao`]: o resultado aplicado ao projeto por transação ([`recalcular_movel`]) e a
//!   simulação ([`comparar_movel`]).
//! - [`limites`]: o mínimo e o máximo das medidas da caixa (50 mm e o tamanho da chapa).
//! - [`livre`]: [`aplicar_ferragem`] no móvel livre.
//! - [`pontos_de_partida`]: as receitas de partida da biblioteca (balcão, aéreo, torre, gaveteiro,
//!   balcão misto, aéreo basculante, nicho, balcão de pia e roupeiro de correr).
//! - [`insercao`]: a posição de uma peça nova (divisória ou prateleira) dentro de um vão, as
//!   ferramentas da faixa e os limites que recusam uma posição sem folga. Usada pelo editor do
//!   Windows e pelo croqui do iPad.
//! - [`vaos`]: dividir, juntar e pôr prateleira num vão da receita, e tirar um item dele. Em
//!   erro a receita não muda; a frase é a de [`vaos::ErroDeVao`].
//!
//! # Geometria do móvel
//!
//! Origem no canto frontal inferior esquerdo, no chão. X = largura (esquerda → direita),
//! Y = profundidade (frente → fundo), Z = para cima. A caixa começa em `z` = altura da base
//! (pés ou rodapé); `Caixa::altura` não inclui a base e `Caixa::profundidade` não inclui a
//! porta (frentes sobrepostas ficam em `y` negativo). A orientação de cada papel está em
//! [`motor::orientacoes`].
#![forbid(unsafe_code)]

pub mod aplicacao;
pub mod catalogo;
pub mod forma3d;
pub mod geometria;
pub mod ids;
pub mod insercao;
pub mod limites;
pub mod livre;
pub mod medidas;
pub mod modulos_em_texto;
pub mod motor;
pub mod pendencia;
pub mod pontos_de_partida;
pub mod regras;
pub mod vaos;
pub mod verificacao;

pub use aplicacao::{
    Diferenca, ErroAplicacao, ResumoGeracao, comparar_movel, recalcular_movel,
    usinagens_da_ferragem,
};
pub use catalogo::{Catalogo, CatalogoMapa};
pub use ids::{FonteIds, IdsAleatorios, IdsSequenciais};
pub use livre::{AplicacaoFerragem, aplicar_ferragem, aplicar_ferragem_no_projeto};
pub use motor::{
    ChapaGerada, ChavesPrevistas, Entrada, ErroGeracao, FerragemGerada, GeometriaDoVao, Geracao,
    PrevisaoDoMotor, chave_ferragem, chaves_previstas, geometria_dos_vaos, gerar,
};
pub use pendencia::{CodigoPendencia, Pendencia};
pub use verificacao::{Achado, itens_usados, verificar, verificar_moveis};

/// Versão do motor de caixa. Sobe sempre que uma mudança no programa puder alterar as
/// chapas, ferragens ou usinagens geradas para uma mesma receita. É gravada em
/// `Receita::motor`; nada é recalculado sozinho quando ela muda.
///
/// - 1 e 2: versões anteriores ao pistão (ver o histórico do git).
/// - 3: pistão (articulador) da frente basculante (`RegraFuracao::Pistao`, `Frente::pistao`).
/// - 4: portas de correr com trilho (`TipoFrente::Correr`, `RegraFuracao::Trilho`, `Papel::PortaCorrer`,
///   recuo do interior; montagem por dentro e por fora, esta com o tampo e a base avançando
///   para a frente). As receitas sem frente de correr geram o mesmo de antes.
/// - 5: cantos entre trechos (L e U, F2a).
/// - 6: régua de ajuste do canto como chapa ([`Papel::Regua`](modelo::Papel), F2b). Com régua
///   zero (e nos móveis de um trecho) as chapas são as de antes.
/// - 7: canto aberto (F2c). No canto aberto compatível a lateral da ponta de canto do trecho que
///   para sai, entra o reforço de canto ([`Papel::ReforcoDeCanto`](modelo::Papel)) e a prateleira
///   do trecho que passa vira prateleira de canto (com recorte). Cego, régua e móveis de um
///   trecho geram as mesmas chapas de antes.
/// - 8: coluna de canto no canto aberto: a régua do canto vale também no aberto (a mesma folga
///   e a mesma peça ([`Papel::Regua`](modelo::Papel)) do cego, ao lado do reforço de canto). Com
///   régua zero, cego e móveis de um trecho geram as mesmas chapas de antes.
/// - 9: porta de canto ([`TipoFrente::PortaDeCanto`](modelo::TipoFrente)) com a dobradiça de
///   ligação entre as folhas, e ferragem de canto no vão ([`Item::FerragemDeCanto`](modelo::Item)).
///   Receitas sem elas geram o mesmo de antes.
/// - 10: cabideiro no vão ([`Item::Cabideiro`](modelo::Item)): tubo e suportes. Receitas sem ele
///   geram o mesmo de antes.
/// - 11: tamponamento por trecho (`Trecho::acabamentos`): chapas de acabamento por fora da caixa.
///   Receitas sem ele geram o mesmo de antes.
/// - 12: canto diagonal ([`TipoDeCanto::Diagonal`](modelo::TipoDeCanto)): base e tampo do trecho
///   que para em trapézio, prateleira de canto até a diagonal e porta girada a 45°. Receitas sem
///   ele geram o mesmo de antes.
/// - 13: arremate contra parede e teto (`Acabamentos::arremate`). Receitas sem ele geram o mesmo
///   de antes.
/// - 14: o canto diagonal fora da regra de medidas (t < 150 mm, B < 120 mm, rodapé fora do móvel)
///   cai no aberto com pendência. Diagonais dentro da regra e receitas sem diagonal geram o mesmo
///   de antes.
pub const VERSAO_MOTOR: u32 = 14;
