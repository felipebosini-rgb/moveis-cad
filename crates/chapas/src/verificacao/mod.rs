//! Verificações de fabricação.
//!
//! O programa confere o projeto a cada alteração e devolve uma lista de [`Achado`]s que leva
//! até a peça. **Erro** impede a exportação para o corte, **aviso** pede confirmação ("ciente")
//! e **informação** só aparece na lista. Especificação: seção "Verificações de fabricação" de
//! `docs/especificacoes/2026-12-04-nucleo-de-chapas.md`.
//!
//! # Uso
//!
//! - [`verificar`]: projeto inteiro. [`verificar_moveis`]: só os móveis dados. Usam o contexto
//!   padrão, com a previsão de chaves do motor ([`PrevisaoDoMotor`](crate::motor::PrevisaoDoMotor)).
//! - [`verificar_com`] e [`verificar_moveis_com`]: o mesmo com o [`Contexto`] dado por quem
//!   chama (por exemplo, com as revisões do catálogo da empresa). Todas são funções puras e determinísticas (mesma entrada, mesma lista, ordenada por
//!   móvel, código e objetos) e nunca entram em pânico.
//! - [`moveis_afetados`]: dado o [`Registro`](modelo::Registro) de uma transação, os móveis
//!   que precisam ser conferidos de novo.
//! - [`pode_exportar`], [`pendentes_de_ciencia`] e [`aviso_aceito_de`] fecham o ciclo de
//!   aceitar um aviso: grava-se o [`AvisoAceito`](modelo::AvisoAceito) numa transação e o
//!   achado passa a sair com `aceito = true`, até que uma das peças envolvidas mude (a
//!   impressão digital muda e o aviso volta). Erro nunca é aceitável.
//! - O [`Contexto`] leva o que não está no projeto: a [`PrevisaoDeChaves`] (a do motor de
//!   geração vem sempre no contexto padrão; dela dependem o ajuste órfão e os erros `CH020`,
//!   `CH023`, `CH026` e `CH027`), as [`RevisoesDoCatalogo`] (sem elas
//!   não se avalia revisão antiga) e a versão atual do motor.
//!
//! # Códigos
//!
//! | Código | Verificação | Nível |
//! | --- | --- | --- |
//! | `CH001` | Peça maior que a chapa inteira, contando veio e refilo | Erro |
//! | `CH002` | Usinagem que sai da peça, ou furo não passante que atravessa | Erro |
//! | `CH003` | Duas usinagens que se sobrepõem na mesma peça | Erro |
//! | `CH004` | Furo de borda em chapa fina demais para o diâmetro | Erro |
//! | `CH005` | Ferragem sem as chapas que ela une, ou com regra que não serve à espessura | Erro |
//! | `CH006` | Rasgo mais estreito que o fundo que entra nele | Erro |
//! | `CH007` | Dobradiça que não serve à sobreposição da porta | Erro |
//! | `CH008` | Corrediça mais comprida que a profundidade interna | Erro |
//! | `CH009` | Peça com medida zero, negativa ou menor que o mínimo do fornecedor | Erro |
//! | `CH010` | Furo a menos da distância mínima da borda | Aviso |
//! | `CH011` | Prateleira com vão livre acima do limite do material | Aviso |
//! | `CH012` | Porta com menos dobradiças que a tabela pede para a altura | Aviso |
//! | `CH013` | Porta mais larga que o limite | Aviso |
//! | `CH014` | Frentes vizinhas com veio em sentidos diferentes | Aviso |
//! | `CH015` | Borda à vista sem fita | Aviso |
//! | `CH016` | Chapas do mesmo móvel que se atravessam | Aviso |
//! | `CH017` | Ajuste manual órfão | Aviso |
//! | `CH018` | Material ou ferragem com revisão antiga em relação ao catálogo | Informação |
//! | `CH019` | Móvel gerado por outra versão do motor (anterior ou mais nova) | Informação |
//! | `CH020` | Junção estrutural da caixa sem nenhuma ferragem de junção | Erro |
//! | `CH021` | Porta sem dobradiça, ou fora da tabela de dobradiças | Erro |
//! | `CH022` | Lateral de gaveta sem corrediça | Erro |
//! | `CH023` | Ferragem prevista pelas regras que falta no projeto | Erro |
//! | `CH024` | Receita que gera peças em conflito | Erro |
//! | `CH025` | Suporte de prateleira fora da projeção da prateleira | Erro |
//! | `CH026` | A receita pede uma peça ou ferragem que não pôde ser gerada | Erro |
//! | `CH027` | Móvel alterado e não recalculado | Erro |
//! | `CH028` | Cabideiro com vão livre acima do limite do tubo, sem apoio no meio | Aviso |
//! | `CH029` | Cabideiro em vão raso ou baixo demais para o tubo | Aviso |
//! | `CH030` | Cabideiro sem suporte nas laterais | Aviso |
//! | `CH031` | Lateral à vista coberta por tamponamento | Aviso |
//! | `CH032` | Arremate lateral com folga acima de 150 mm (régua larga empena) | Aviso |
//! | `CH033` | Arremate com folga menor que a espessura da chapa: sai sem retorno | Aviso |
//!
//! Os códigos são fixos e **nunca reaproveitados**. De `CH020` em diante são acréscimos à
//! tabela da especificação, para que "o que não tiver solução vira erro de verificação"
//! valha de fato: o que o motor não consegue colocar (e só relata como pendência, que não é
//! gravada) aparece aqui e impede a exportação. A tabela de cada pendência do motor e o erro
//! que ela vira está em [`destino_da_pendencia`] (`CH026`, `CH027`).
//!
//! # Móvel com receita: o que se compara com o motor
//!
//! - Gerado pela versão atual do motor e igual ao que o recálculo daria: `CH020`, `CH023` e
//!   `CH026` comparam o projeto com a receita.
//! - Gerado pela versão atual, mas alterado e não recalculado (o recálculo mudaria o
//!   projeto): só o `CH027`, um erro claro no lugar de vários derivados.
//! - Gerado por outra versão do motor (anterior, ou mais nova, de um arquivo gravado por um
//!   programa mais novo): a informação `CH019` (nada recalcula sozinho), e o que está gravado
//!   continua conferido: as verificações das peças gravadas (`CH001` a `CH016`, `CH021`,
//!   `CH022`, `CH024`, `CH025`) e o `CH020`, que nesse móvel acha as junções pela geometria
//!   gravada. `CH023`, `CH026` e `CH027` comparam com o motor atual e não rodam.
//! - **Decisão pendente do dono do produto:** a regra completa de exportação de móvel de
//!   versão anterior (exigir ou não o recálculo antes de exportar). Hoje ele exporta se as
//!   verificações das peças gravadas não acusarem erro.
//!
//! # Convenções que as verificações assumem
//!
//! - Sistema local da chapa e das usinagens: módulo [`modelo::usinagem`].
//! - Espaço do móvel: X na largura, Y na profundidade, Z na altura; a frente do móvel fica do
//!   lado de −Y (ver o módulo `espaco`). As rotações de chapa são múltiplos de 90°.
//! - Limites (distância da borda, vão de prateleira, largura de porta, peça mínima, fita)
//!   vêm do [`PadraoConstrutivo`](modelo::PadraoConstrutivo) da receita do móvel; móvel livre
//!   usa `PadraoConstrutivo::default()`.
//! - Onde a especificação deixa a regra em aberto, cada módulo documenta a leitura escolhida,
//!   sempre a que evita falso alarme num armário normal.
//! - Peça com medida zero ou negativa é acusada pelo `CH009` e fica fora das verificações
//!   geométricas.
//! - Achados de um mesmo tipo na mesma chapa (ou nas mesmas peças) saem agrupados num só, com
//!   as ocorrências na mensagem.

mod achado;
mod afetados;
mod arremates;
mod atravessam;
mod cabideiros;
mod conferencia;
mod corredicas;
mod dobradicas;
mod espaco;
mod ferragens;
mod fitas;
mod formas;
mod fundo;
mod furos;
mod geracao;
mod impressao;
mod informacoes;
mod juncoes;
mod limites_da_peca;
mod orfaos;
pub(crate) mod pecas;
mod portas;
mod prateleiras;
mod receita;
mod saida;
pub(crate) mod sobreposicao;
mod tamponamentos;
mod texto;
mod uso;
mod vista;

pub use achado::{
    Achado, ChavesPrevistas, Codigo, Contexto, Nivel, PrevisaoDeChaves, RevisoesDoCatalogo,
    aviso_aceito_de, pendentes_de_ciencia, pode_exportar,
};
pub use afetados::moveis_afetados;
pub use conferencia::{verificar, verificar_com, verificar_moveis, verificar_moveis_com};
pub use geracao::{DestinoDaPendencia, destino_da_pendencia};
pub use impressao::fnv1a_64;
pub use uso::itens_usados;
