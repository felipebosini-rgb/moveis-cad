//! Erro do modelo: transação recusada, validação, registro que não confere.

use std::fmt;

use crate::ajuste::Alvo;
use crate::ambiente::{Ambiente, Parede};
use crate::apresentacao::Desenho2D;
use crate::catalogo::Material;
use crate::chapa::Chapa;
use crate::desenho2d::Entidade2D;
use crate::geometria::{COORDENADA_MAXIMA, MAX_PONTOS_CONTORNO};
use crate::id::Id;
use crate::malha::{ObjetoMalha, Recurso};
use crate::medida::Medida;
use crate::movel::{FerragemAplicada, Movel};
use crate::objeto::IdQualquer;
use crate::receita::{LadoDoArremate, LadoDoTamponamento, RecusaDoArremate, RecusaDoTamponamento};

/// Por que a camada atual de um desenho 2D não vale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotivoCamadaAtual {
    /// A camada não está na tabela de camadas do desenho.
    Inexistente,
    /// A camada está congelada (a camada atual não se congela).
    Congelada,
    /// É a `0`: a `0` é o padrão e se guarda como `None`, para o mesmo estado ter um valor só.
    ZeroExplicita,
}

impl fmt::Display for MotivoCamadaAtual {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MotivoCamadaAtual::Inexistente => "a camada não existe",
            MotivoCamadaAtual::Congelada => "a camada está congelada",
            MotivoCamadaAtual::ZeroExplicita => "a camada 0 é o padrão e se guarda como vazia",
        })
    }
}

/// Tipo de material que um campo exige.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipoEsperado {
    Chapa,
    Fita,
}

impl fmt::Display for TipoEsperado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TipoEsperado::Chapa => "chapa",
            TipoEsperado::Fita => "fita",
        })
    }
}

/// Por que uma operação no modelo foi recusada. A mensagem (`Display`) é em português e
/// pode ir para o usuário.
///
/// O `campo` dos erros de validação é o caminho do campo dentro do objeto, por exemplo
/// `fitas.c1`, `usinagens[2].diametro` ou `receita.frentes[0].dobradica`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Erro {
    /// Um campo aponta para um objeto que não existe.
    ReferenciaInexistente {
        objeto: IdQualquer,
        campo: String,
        alvo: IdQualquer,
    },
    /// A transação removeu um objeto que outro ainda usa.
    ObjetoReferenciado {
        objeto: IdQualquer,
        referenciado_por: IdQualquer,
        campo: String,
    },
    /// A operação pediu um objeto que não existe.
    ObjetoInexistente { objeto: IdQualquer },
    /// Inserção com um identificador que já existe.
    IdRepetido { objeto: IdQualquer },
    /// O material existe, mas é do tipo errado para o campo.
    TipoDeMaterialErrado {
        objeto: IdQualquer,
        campo: String,
        material: Id<Material>,
        esperado: TipoEsperado,
    },
    /// Medida que não pode ser negativa.
    MedidaNegativa {
        objeto: IdQualquer,
        campo: String,
        valor: Medida,
    },
    /// Número decimal não finito (não cabe no JSON).
    NumeroInvalido { objeto: IdQualquer, campo: String },
    /// Medida que precisa ser maior que zero (diâmetro, passo, incremento).
    MedidaNaoPositiva {
        objeto: IdQualquer,
        campo: String,
        valor: Medida,
    },
    /// Medida de obra (decimal, em mm) que não pode ser negativa.
    NumeroNegativo {
        objeto: IdQualquer,
        campo: String,
        valor: f64,
    },
    /// Medida de obra (decimal, em mm) que precisa ser maior que zero (pé-direito, altura do
    /// forro).
    NumeroNaoPositivo {
        objeto: IdQualquer,
        campo: String,
        valor: f64,
    },
    /// Contorno de polígono com menos de 3 pontos.
    ContornoComPoucosPontos {
        objeto: IdQualquer,
        campo: String,
        quantidade: usize,
    },
    /// Contorno com uma aresta de comprimento zero (dois pontos consecutivos iguais, contando
    /// do último ao primeiro). `aresta` é o índice do ponto de partida dela.
    ContornoComArestaZero {
        objeto: IdQualquer,
        campo: String,
        aresta: usize,
        /// A aresta é a do fechamento (do último ponto ao primeiro): o último ponto repete o
        /// primeiro.
        fecha_sobre_o_primeiro: bool,
    },
    /// Contorno com mais pontos que [`MAX_PONTOS_CONTORNO`](crate::MAX_PONTOS_CONTORNO).
    ContornoComPontosDemais {
        objeto: IdQualquer,
        campo: String,
        quantidade: usize,
    },
    /// Ponto do contorno com coordenada fora do limite
    /// ([`COORDENADA_MAXIMA`](crate::COORDENADA_MAXIMA)). `campo` aponta o ponto
    /// (`contorno[2]`, a partir de 0).
    CoordenadaForaDoLimite { objeto: IdQualquer, campo: String },
    /// Contorno que não é polígono simples: as arestas `a` e `b` (índices dos pontos de
    /// partida) se cruzam, se tocam ou se sobrepõem.
    ContornoComArestasQueSeTocam {
        objeto: IdQualquer,
        campo: String,
        a: usize,
        b: usize,
    },
    /// Contorno sem área (pontos alinhados).
    ContornoSemArea { objeto: IdQualquer, campo: String },
    /// Abertura de laje que sai do contorno externo da laje.
    AberturaForaDaLaje { objeto: IdQualquer, indice: usize },
    /// Duas aberturas da mesma laje se cruzam, se tocam ou uma está dentro da outra.
    AberturasDaLajeSeSobrepoem {
        objeto: IdQualquer,
        primeira: usize,
        segunda: usize,
    },
    /// Forro que não cabe sob a laje: `altura + espessura` passa do pé-direito efetivo do
    /// cômodo.
    ForroAcimaDoPeDireito {
        objeto: IdQualquer,
        altura: f64,
        espessura: f64,
        pe_direito: f64,
    },
    /// Água de cobertura com índices de aresta baixa inválidos ou não consecutivos no contorno.
    ArestaDeAguaInvalida {
        objeto: IdQualquer,
        campo: String,
        a: usize,
        b: usize,
        pontos: usize,
    },
    /// Cobertura com 2 ou mais águas sobre contorno não convexo: o esqueleto reto só vale em
    /// polígono convexo. Recusada quando a transação cria ou muda o contorno ou as águas.
    CoberturaNaoConvexaComVariasAguas { objeto: IdQualquer },
    /// Cobertura com a beira de uma água cortando o contorno (S6): a reta de beiral deixa parte do
    /// contorno do lado de fora, então a beira não é o ponto mais baixo da água. Recusada quando a
    /// transação cria ou muda o contorno ou as águas, como o S1.
    CoberturaComBeiraCortandoOContorno { objeto: IdQualquer },
    /// Escada ou rampa com níveis de saída e chegada iguais ou com chegada abaixo/igual à saída.
    NiveisDaEscadaInvalidos {
        objeto: IdQualquer,
        motivo: &'static str,
    },
    /// Escada ou rampa cujo caminho tem comprimento útil zero.
    CaminhoDaEscadaSemComprimento { objeto: IdQualquer },
    /// Lista que precisa ter pelo menos um elemento (tabela de quantidade, profundidades do
    /// tambor).
    TabelaVazia { objeto: IdQualquer, campo: String },
    /// Faixa de tabela com limite que não é maior que o da faixa anterior (ou faixa depois
    /// de uma faixa aberta). `campo` aponta a faixa fora de ordem.
    FaixasForaDeOrdem { objeto: IdQualquer, campo: String },
    /// Tabela de quantidade cuja última faixa tem limite: medidas acima dele ficariam sem
    /// quantidade.
    UltimaFaixaFechada { objeto: IdQualquer, campo: String },
    /// Faixa de comprimentos da corrediça com o mínimo maior que o máximo.
    ComprimentosIncoerentes { objeto: IdQualquer, campo: String },
    /// Limite máximo menor que o mínimo (por exemplo, a espessura máxima de chapa abaixo da
    /// mínima).
    MaximoMenorQueMinimo { objeto: IdQualquer, campo: String },
    /// Número finito, mas fora da faixa que o campo aceita (`minimo` a `maximo`).
    ForaDaFaixa {
        objeto: IdQualquer,
        campo: String,
        minimo: f64,
        maximo: f64,
    },
    /// Lista com mais elementos que o máximo aceito (`maximo`).
    ListaGrandeDemais {
        objeto: IdQualquer,
        campo: String,
        maximo: usize,
    },
    /// Modelo livre cuja geometria tem `formato` que este programa não conhece (`esperado` é o atual).
    FormatoDeGeometriaDesconhecido {
        objeto: IdQualquer,
        formato: u32,
        esperado: u32,
    },
    /// Geometria de modelo livre com mais elementos que o teto (`maximo`).
    GeometriaComElementosDemais {
        objeto: IdQualquer,
        quantidade: usize,
        maximo: usize,
    },
    /// Geometria de modelo livre com mais bytes de JSON que o teto (`maximo`).
    GeometriaComBytesDemais {
        objeto: IdQualquer,
        bytes: usize,
        maximo: usize,
    },
    /// A soma dos bytes JSON dos modelos livres passa do teto (`maximo`) e a transação a aumenta.
    SomaDeModelosLivresDemais { bytes: usize, maximo: usize },
    /// Seção da geometria que não se grava e relê igual: o nome `formato` (é do cabeçalho), ou um
    /// valor simples que é objeto JSON (vira tabela ao reler).
    SecaoDeGeometriaInvalida { objeto: IdQualquer, secao: String },
    /// Geometria de modelo livre com um valor mais fundo que o teto (`maximo`).
    GeometriaComProfundidadeDemais { objeto: IdQualquer, maximo: usize },
    /// Lista com um elemento repetido (um índice que aparece duas vezes, por exemplo).
    ElementoRepetido { objeto: IdQualquer, campo: String },
    /// Lista que precisa estar ordenada (por exemplo `partes_em_quarentena` ou `quarentena.codigos`).
    ListaForaDeOrdem { objeto: IdQualquer, campo: String },
    /// `recurso_original` de um objeto de malha aponta para o mesmo recurso que `recurso`.
    RecursoOriginalIgualAoRecurso { objeto: IdQualquer },
    /// Matriz de rotação que não é rotação (não ortonormal ou com determinante diferente de
    /// +1, além de [`TOLERANCIA_ROTACAO`](crate::TOLERANCIA_ROTACAO)).
    RotacaoInvalida { objeto: IdQualquer, campo: String },
    /// Árvore de vãos da receita mais funda que
    /// [`PROFUNDIDADE_MAXIMA_VAOS`](crate::PROFUNDIDADE_MAXIMA_VAOS).
    VaosProfundosDemais { movel: Id<Movel>, maximo: usize },
    /// Receita sem nenhum trecho (o mínimo é 1).
    SemTrechos { movel: Id<Movel> },
    /// Cantos da receita que não formam um L (2 trechos, 1 canto) ou um U (3 trechos, 2
    /// cantos, o do meio passa nos dois e os lados são diferentes), ou um canto com régua
    /// fora da faixa. `motivo` diz qual.
    CantoInvalido {
        movel: Id<Movel>,
        motivo: &'static str,
    },
    /// Receita com mais trechos que [`TRECHOS_MAXIMOS`](crate::TRECHOS_MAXIMOS).
    TrechosDemais {
        movel: Id<Movel>,
        quantidade: usize,
        maximo: usize,
    },
    /// Trilho de correr com a largura menor que a que os planos pedem (`(planos − 1)` vezes a
    /// distância entre planos).
    LarguraDoTrilhoPequena { objeto: IdQualquer, campo: String },
    /// Frente de correr com menos folhas que o mínimo ou mais que o máximo.
    FolhasForaDoLimite {
        movel: Id<Movel>,
        frente: u32,
        quantidade: usize,
        minimo: usize,
        maximo: usize,
    },
    /// Frente do tipo `Correr` sem os dados das folhas.
    CorrerSemFolhas { movel: Id<Movel>, frente: u32 },
    /// Frente que não é de correr com dados de folhas de correr.
    FolhasEmFrenteQueNaoCorre { movel: Id<Movel>, frente: u32 },
    /// Frente que não é a porta de canto com dobradiça de ligação (só a porta de canto usa).
    LigacaoForaDaPortaDeCanto { movel: Id<Movel>, frente: u32 },
    /// Frente de correr com dobradiça ou pistão (ferragens de porta de abrir e de basculante).
    FerragemDeAbrirEmCorrer {
        movel: Id<Movel>,
        frente: u32,
        campo: String,
    },
    /// O trilho ou as roldanas de uma frente de correr são um item de catálogo com regra de
    /// furação de outro modelo (o trilho precisa de regra de trilho; as roldanas, sem usinagem).
    ItemDeCorrerDeOutraRegra {
        movel: Id<Movel>,
        frente: u32,
        campo: String,
        esperada: &'static str,
    },
    /// O tubo ou o suporte do cabideiro de um vão não tem a regra de furação que o serviço pede
    /// (`campo` é `tubo` ou `suporte`).
    ItemDeCabideiroDeOutraRegra {
        movel: Id<Movel>,
        no: u32,
        campo: String,
        esperada: &'static str,
    },
    /// O vão do cabideiro tem outro item (ou outro cabideiro): o cabideiro só vai em vão folha
    /// vazio.
    CabideiroComOutroItem { movel: Id<Movel>, no: u32 },
    /// Tamponamento num lado do trecho que encosta em canto (a chapa não teria onde ficar: o
    /// outro trecho do canto ocupa aquela face).
    TamponamentoNoCanto {
        movel: Id<Movel>,
        trecho: usize,
        lado: LadoDoTamponamento,
    },
    /// Tamponamento inferior num trecho que não é suspenso (com pés ou rodapé o rodapé ocupa o
    /// lugar; no chão não há espaço).
    TamponamentoInferiorSemSuspenso { movel: Id<Movel>, trecho: usize },
    /// Tamponamento do trecho que passa num canto quando o que para nele é mais alto (superior)
    /// ou tem a base mais baixa (inferior): a chapa bateria nele.
    TamponamentoAlturaNoCanto {
        movel: Id<Movel>,
        trecho: usize,
        vizinho: usize,
        lado: LadoDoTamponamento,
    },
    /// Arremate num lado (esquerdo ou direito) do trecho que encosta em canto: a outra peça do
    /// canto ocupa a face.
    ArremateNoCanto {
        movel: Id<Movel>,
        trecho: usize,
        lado: LadoDoArremate,
    },
    /// Arremate superior do trecho que passa num canto quando o que para nele é mais alto.
    ArremateAlturaNoCanto {
        movel: Id<Movel>,
        trecho: usize,
        vizinho: usize,
    },
    /// Arremate superior de um trecho que está num canto diagonal (ainda sem arremate superior).
    ArremateCantoDiagonal { movel: Id<Movel>, trecho: usize },
    /// Usinagem extra de um ajuste com origem diferente de
    /// [`OrigemUsinagem::Manual`](crate::OrigemUsinagem::Manual).
    UsinagemExtraNaoManual { objeto: IdQualquer, campo: String },
    /// Chapa ou ferragem gerada pela receita (com chave) num móvel sem receita.
    GeradaEmMovelLivre {
        objeto: IdQualquer,
        movel: Id<Movel>,
    },
    /// Usinagem de uma ferragem numa chapa que essa ferragem não une.
    UsinagemForaDaFerragem {
        objeto: IdQualquer,
        campo: String,
        ferragem: Id<FerragemAplicada>,
    },
    /// Dois recursos com o mesmo conteúdo (o mesmo hash).
    RecursoRepetido {
        objeto: IdQualquer,
        igual_a: Id<Recurso>,
    },
    /// Imagem de material (cor, relevo, rugosidade) que é um recurso de outro tipo: só png, jpg
    /// e jpeg. `campo` é o caminho do campo que cita o recurso.
    RecursoNaoEImagem {
        objeto: IdQualquer,
        campo: String,
        extensao: String,
    },
    /// Duas entidades do mesmo desenho 2D com o mesmo identificador.
    EntidadeRepetida {
        desenho: Id<Desenho2D>,
        entidade: Id<Entidade2D>,
    },
    /// Ligação de cota ou contorno de janela que aponta para uma entidade que não está na
    /// mesma lista (modelo ou folha) do desenho 2D. `campo` é o caminho da referência.
    ReferenciaDeDesenhoInvalida {
        desenho: Id<Desenho2D>,
        campo: String,
        entidade: Id<Entidade2D>,
    },
    /// A camada atual (`camada_atual`) do desenho 2D não vale: não existe, está congelada, ou é a
    /// `0` escrita em vez de `None`.
    CamadaAtualInvalida {
        desenho: Id<Desenho2D>,
        nome: String,
        motivo: MotivoCamadaAtual,
    },
    /// Texto de usuário que não vale (nome vazio, grande demais, com caractere de controle, data
    /// que não existe...). `motivo` diz o que há de errado.
    TextoInvalido {
        objeto: IdQualquer,
        campo: String,
        motivo: &'static str,
    },
    /// Valor que não está no conjunto que o campo aceita (`aceitos` diz quais, em texto).
    ValorNaoAceito {
        objeto: IdQualquer,
        campo: String,
        aceitos: String,
    },
    /// Dois desenhos 2D do mesmo dono de vista ou de prancha (cada vista e cada prancha tem no
    /// máximo um).
    DonoComDesenhoRepetido {
        desenho: Id<Desenho2D>,
        igual_a: Id<Desenho2D>,
    },
    /// Ao fundir dois registros, o "antes" do seguinte não é o "depois" do anterior.
    RegistrosDesconexos { objeto: IdQualquer },
    /// Dois nós da receita com o mesmo número.
    NoRepetido { movel: Id<Movel>, no: u32 },
    /// Nó da receita com número igual ou maior que o contador `proximo_no`.
    NoForaDoContador {
        movel: Id<Movel>,
        no: u32,
        proximo_no: u32,
    },
    /// Frente que cobre um nó que não é vão do interior.
    NoDeVaoInexistente {
        movel: Id<Movel>,
        frente: u32,
        no: u32,
    },
    /// Frente que cobre um vão de outro trecho (uma frente só cobre vãos do próprio trecho).
    FrenteCobreVaoDeOutroTrecho {
        movel: Id<Movel>,
        frente: u32,
        no: u32,
        /// Posição do trecho da frente.
        trecho: usize,
    },
    /// Dois objetos gerados do mesmo móvel com a mesma chave.
    ChaveRepetida {
        movel: Id<Movel>,
        objeto: IdQualquer,
        chave: Alvo,
    },
    /// Ajuste com uma mudança que não serve ao tipo de alvo (por exemplo trocar o item de
    /// uma chapa).
    AjusteIncompativel {
        movel: Id<Movel>,
        indice: usize,
        mudanca: &'static str,
        alvo: &'static str,
    },
    /// Móvel encostado em parede de outro ambiente.
    ParedeDeOutroAmbiente {
        movel: Id<Movel>,
        parede: Id<Parede>,
    },
    /// Dois móveis com o mesmo número fixo.
    NumeroDeMovelRepetido { movel: Id<Movel>, numero: u32 },
    /// Móvel com número igual ou maior que o contador `proximo_numero_movel`.
    NumeroDeMovelForaDoContador {
        movel: Id<Movel>,
        numero: u32,
        proximo: u32,
    },
    /// Contador de números de móvel zerado (o primeiro número é 1).
    ContadorDeMoveisZerado,
    /// Parede de comprimento zero (as pontas no mesmo ponto). Recusada na criação e edição do
    /// usuário (`Projeto::transacao`), nunca ao abrir arquivo.
    ParedeSemComprimento { objeto: IdQualquer },
    /// A transação muda a malha que é o modelo do arquiteto (a referência de uma remessa) num campo
    /// que a conferência lê: recurso, escala, partes ocultas ou quarentena. Recusada só na mudança
    /// da pessoa (`Projeto::transacao`), nunca ao desfazer, refazer ou recuperar.
    ReferenciaDoArquiteto { malha: Id<ObjetoMalha> },
    /// Dois ambientes com o mesmo código fixo.
    CodigoDeAmbienteRepetido { ambiente: Id<Ambiente>, codigo: u32 },
    /// Ambiente com código igual ou maior que o contador `proximo_codigo_ambiente`.
    CodigoDeAmbienteForaDoContador {
        ambiente: Id<Ambiente>,
        codigo: u32,
        proximo: u32,
    },
    /// Contador de códigos de ambiente zerado (o primeiro código é 1).
    ContadorDeAmbientesZerado,
    /// Duas chapas do mesmo móvel com o mesmo número de peça.
    NumeroDePecaRepetido { chapa: Id<Chapa>, numero: u32 },
    /// Chapa com número igual ou maior que o contador `proximo_numero_peca` do móvel.
    NumeroDePecaForaDoContador {
        chapa: Id<Chapa>,
        numero: u32,
        proximo: u32,
    },
    /// Contador de números de peça de um móvel zerado (o primeiro número é 1).
    ContadorDePecasZerado { movel: Id<Movel> },
    /// Item de ferragem com `pecas_por_unidade` igual a zero (o mínimo é 1).
    PecasPorUnidadeZero { objeto: IdQualquer },
    /// Versão do formato diferente da que este programa entende.
    VersaoDeFormato { encontrada: u32, esperada: u32 },
    /// Ao aplicar um registro, o estado atual de um objeto não era o "antes" do registro.
    RegistroNaoConfere { objeto: IdQualquer },
    /// Recusa vinda do código que chamou a transação.
    Recusado(String),
}

impl Erro {
    /// Põe um prefixo no caminho do campo (por exemplo `usinagens[3]`), quando o erro tem
    /// campo.
    pub(crate) fn prefixar_campo(mut self, prefixo: &str) -> Self {
        match &mut self {
            Erro::ReferenciaInexistente { campo, .. }
            | Erro::ObjetoReferenciado { campo, .. }
            | Erro::TipoDeMaterialErrado { campo, .. }
            | Erro::MedidaNegativa { campo, .. }
            | Erro::NumeroInvalido { campo, .. }
            | Erro::MedidaNaoPositiva { campo, .. }
            | Erro::NumeroNegativo { campo, .. }
            | Erro::NumeroNaoPositivo { campo, .. }
            | Erro::ContornoComPoucosPontos { campo, .. }
            | Erro::ContornoComArestaZero { campo, .. }
            | Erro::ContornoComPontosDemais { campo, .. }
            | Erro::CoordenadaForaDoLimite { campo, .. }
            | Erro::ContornoComArestasQueSeTocam { campo, .. }
            | Erro::ContornoSemArea { campo, .. }
            | Erro::ArestaDeAguaInvalida { campo, .. }
            | Erro::TabelaVazia { campo, .. }
            | Erro::FaixasForaDeOrdem { campo, .. }
            | Erro::UltimaFaixaFechada { campo, .. }
            | Erro::ComprimentosIncoerentes { campo, .. }
            | Erro::MaximoMenorQueMinimo { campo, .. }
            | Erro::ForaDaFaixa { campo, .. }
            | Erro::LarguraDoTrilhoPequena { campo, .. }
            | Erro::ListaGrandeDemais { campo, .. }
            | Erro::ElementoRepetido { campo, .. }
            | Erro::ListaForaDeOrdem { campo, .. }
            | Erro::TextoInvalido { campo, .. }
            | Erro::ValorNaoAceito { campo, .. }
            | Erro::RecursoNaoEImagem { campo, .. }
            | Erro::RotacaoInvalida { campo, .. }
            | Erro::UsinagemExtraNaoManual { campo, .. }
            | Erro::UsinagemForaDaFerragem { campo, .. } => {
                *campo = if campo.is_empty() {
                    prefixo.to_owned()
                } else {
                    format!("{prefixo}.{campo}")
                };
            }
            _ => {}
        }
        self
    }
}

impl RecusaDoTamponamento {
    /// O erro da validação para esta recusa, no móvel `movel`.
    pub(crate) fn para_erro(self, movel: Id<Movel>) -> Erro {
        match self {
            RecusaDoTamponamento::NoCanto { trecho, lado } => Erro::TamponamentoNoCanto {
                movel,
                trecho,
                lado,
            },
            RecusaDoTamponamento::InferiorSemSuspenso { trecho } => {
                Erro::TamponamentoInferiorSemSuspenso { movel, trecho }
            }
            RecusaDoTamponamento::AlturaNoCanto {
                trecho,
                vizinho,
                lado,
            } => Erro::TamponamentoAlturaNoCanto {
                movel,
                trecho,
                vizinho,
                lado,
            },
        }
    }
}

impl RecusaDoArremate {
    /// O erro da validação para esta recusa, no móvel `movel`.
    pub(crate) fn para_erro(self, movel: Id<Movel>) -> Erro {
        match self {
            RecusaDoArremate::NoCanto { trecho, lado } => Erro::ArremateNoCanto {
                movel,
                trecho,
                lado,
            },
            RecusaDoArremate::AlturaNoCanto { trecho, vizinho } => Erro::ArremateAlturaNoCanto {
                movel,
                trecho,
                vizinho,
            },
            RecusaDoArremate::CantoDiagonal { trecho } => {
                Erro::ArremateCantoDiagonal { movel, trecho }
            }
        }
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::ReferenciaInexistente {
                objeto,
                campo,
                alvo,
            } => write!(
                f,
                "{objeto}: o campo {campo} aponta para {alvo}, que não existe"
            ),
            Erro::ObjetoReferenciado {
                objeto,
                referenciado_por,
                campo,
            } => write!(
                f,
                "não é possível remover {objeto}: ainda é usado por {referenciado_por} (campo {campo})"
            ),
            Erro::ObjetoInexistente { objeto } => write!(f, "{objeto} não existe"),
            Erro::IdRepetido { objeto } => write!(f, "já existe {objeto}"),
            Erro::TipoDeMaterialErrado {
                objeto,
                campo,
                material,
                esperado,
            } => write!(
                f,
                "{objeto}: o campo {campo} precisa de material do tipo {esperado}, mas o material {material} não é"
            ),
            Erro::MedidaNegativa {
                objeto,
                campo,
                valor,
            } => write!(
                f,
                "{objeto}: o campo {campo} não pode ser negativo ({valor})"
            ),
            Erro::NumeroInvalido { objeto, campo } => {
                write!(f, "{objeto}: o campo {campo} não é um número válido")
            }
            Erro::MedidaNaoPositiva {
                objeto,
                campo,
                valor,
            } => write!(
                f,
                "{objeto}: o campo {campo} precisa ser maior que zero ({valor})"
            ),
            Erro::NumeroNegativo {
                objeto,
                campo,
                valor,
            } => write!(
                f,
                "{objeto}: o campo {campo} não pode ser negativo ({valor} mm)"
            ),
            Erro::NumeroNaoPositivo {
                objeto,
                campo,
                valor,
            } => write!(
                f,
                "{objeto}: o campo {campo} precisa ser maior que zero ({valor} mm)"
            ),
            Erro::ContornoComPoucosPontos {
                objeto,
                campo,
                quantidade,
            } => write!(
                f,
                "{objeto}: o campo {campo} precisa de pelo menos 3 pontos (tem {quantidade})"
            ),
            Erro::ContornoComPontosDemais {
                objeto,
                campo,
                quantidade,
            } => write!(
                f,
                "{objeto}: o campo {campo} tem pontos demais ({quantidade}); o máximo é {MAX_PONTOS_CONTORNO}"
            ),
            Erro::CoordenadaForaDoLimite { objeto, campo } => write!(
                f,
                "{objeto}: o ponto {campo} passa do limite de coordenada (1.000 km, ou {COORDENADA_MAXIMA} mm, em x e em y)"
            ),
            Erro::ContornoComArestaZero {
                objeto,
                campo,
                aresta,
                fecha_sobre_o_primeiro,
            } => {
                if *fecha_sobre_o_primeiro {
                    write!(
                        f,
                        "{objeto}: no campo {campo}, o último ponto (ponto {}) repete o primeiro; o contorno já é fechado sozinho, sem repetir o primeiro ponto no fim",
                        aresta + 1
                    )
                } else {
                    write!(
                        f,
                        "{objeto}: no campo {campo}, a aresta que sai do ponto {} tem comprimento zero (o ponto {} está no mesmo lugar)",
                        aresta + 1,
                        aresta + 2
                    )
                }
            }
            Erro::ContornoComArestasQueSeTocam {
                objeto,
                campo,
                a,
                b,
            } => write!(
                f,
                "{objeto}: o campo {campo} não é um polígono simples: as arestas que saem dos pontos {} e {} se cruzam, se tocam ou se sobrepõem",
                a + 1,
                b + 1
            ),
            Erro::ContornoSemArea { objeto, campo } => {
                write!(f, "{objeto}: o campo {campo} não tem área")
            }
            Erro::AberturaForaDaLaje { objeto, indice } => write!(
                f,
                "{objeto}: a abertura {} sai do contorno da laje",
                indice + 1
            ),
            Erro::AberturasDaLajeSeSobrepoem {
                objeto,
                primeira,
                segunda,
            } => write!(
                f,
                "{objeto}: as aberturas {} e {} da laje se cruzam ou se sobrepõem",
                primeira + 1,
                segunda + 1
            ),
            Erro::ForroAcimaDoPeDireito {
                objeto,
                altura,
                espessura,
                pe_direito,
            } => write!(
                f,
                "{objeto}: o forro não cabe sob a laje: altura ({altura} mm) mais espessura ({espessura} mm) passa do pé-direito do cômodo ({pe_direito} mm)"
            ),
            Erro::ArestaDeAguaInvalida {
                objeto,
                campo,
                a,
                b,
                pontos,
            } => write!(
                f,
                "{objeto}: em {campo}, a aresta ({a}, {b}) precisa apontar para dois vértices consecutivos do contorno ({pontos} pontos)"
            ),
            Erro::CoberturaNaoConvexaComVariasAguas { objeto } => write!(
                f,
                "{objeto}: telhado com várias águas em contorno não convexo ainda não é suportado; divida em coberturas convexas"
            ),
            Erro::CoberturaComBeiraCortandoOContorno { objeto } => write!(
                f,
                "{objeto}: telhado com a beira de uma água cortando o contorno: a beira tem que ser o ponto mais baixo da água; escolha outra aresta ou divida a cobertura"
            ),
            Erro::NiveisDaEscadaInvalidos { objeto, motivo } => {
                write!(f, "{objeto}: níveis da escada inválidos: {motivo}")
            }
            Erro::CaminhoDaEscadaSemComprimento { objeto } => {
                write!(
                    f,
                    "{objeto}: o caminho da escada precisa ter comprimento útil maior que zero"
                )
            }
            Erro::TabelaVazia { objeto, campo } => {
                write!(f, "{objeto}: a tabela {campo} não pode ficar vazia")
            }
            Erro::FaixasForaDeOrdem { objeto, campo } => write!(
                f,
                "{objeto}: a faixa {campo} precisa ter limite maior que o da faixa anterior"
            ),
            Erro::UltimaFaixaFechada { objeto, campo } => write!(
                f,
                "{objeto}: a última faixa de {campo} precisa ficar aberta (sem limite), senão medidas maiores ficam sem quantidade"
            ),
            Erro::ComprimentosIncoerentes { objeto, campo } => write!(
                f,
                "{objeto}: em {campo}, o comprimento mínimo é maior que o máximo"
            ),
            Erro::MaximoMenorQueMinimo { objeto, campo } => write!(
                f,
                "{objeto}: o campo {campo} (limite máximo) é menor que o limite mínimo"
            ),
            Erro::ForaDaFaixa {
                objeto,
                campo,
                minimo,
                maximo,
            } => write!(
                f,
                "{objeto}: o campo {campo} precisa estar entre {minimo} e {maximo}"
            ),
            Erro::ListaGrandeDemais {
                objeto,
                campo,
                maximo,
            } => write!(
                f,
                "{objeto}: a lista {campo} tem elementos demais (no máximo {maximo})"
            ),
            Erro::ElementoRepetido { objeto, campo } => {
                write!(f, "{objeto}: a lista {campo} tem um elemento repetido")
            }
            Erro::FormatoDeGeometriaDesconhecido {
                objeto,
                formato,
                esperado,
            } => write!(
                f,
                "{objeto}: a geometria está no formato {formato}, e este programa lê o formato {esperado}"
            ),
            Erro::GeometriaComElementosDemais {
                objeto,
                quantidade,
                maximo,
            } => write!(
                f,
                "{objeto}: a geometria tem {quantidade} elementos (no máximo {maximo})"
            ),
            Erro::GeometriaComBytesDemais {
                objeto,
                bytes,
                maximo,
            } => write!(
                f,
                "{objeto}: a geometria ocupa {bytes} bytes de JSON (no máximo {maximo}); \
                 divida o modelo em objetos menores ou apague geometria"
            ),
            Erro::SomaDeModelosLivresDemais { bytes, maximo } => write!(
                f,
                "os modelos livres do projeto ocupam {bytes} bytes de JSON no total (no máximo \
                 {maximo}); apague ou reduza modelos livres antes de acrescentar geometria"
            ),
            Erro::SecaoDeGeometriaInvalida { objeto, secao } => write!(
                f,
                "{objeto}: a seção \"{secao}\" da geometria não se grava e se relê igual (o nome \
                 \"formato\" é do cabeçalho, e um valor simples não pode ser um objeto JSON)"
            ),
            Erro::GeometriaComProfundidadeDemais { objeto, maximo } => write!(
                f,
                "{objeto}: a geometria tem níveis de aninhamento demais (no máximo {maximo})"
            ),
            Erro::ListaForaDeOrdem { objeto, campo } => {
                write!(f, "{objeto}: a lista {campo} precisa estar ordenada")
            }
            Erro::RecursoOriginalIgualAoRecurso { objeto } => write!(
                f,
                "{objeto}: o recurso_original não pode ser igual ao recurso"
            ),
            Erro::TextoInvalido {
                objeto,
                campo,
                motivo,
            } => write!(f, "{objeto}: o texto {campo} não vale ({motivo})"),
            Erro::ValorNaoAceito {
                objeto,
                campo,
                aceitos,
            } => write!(f, "{objeto}: o campo {campo} aceita só {aceitos}"),
            Erro::DonoComDesenhoRepetido { desenho, igual_a } => write!(
                f,
                "desenho 2D {desenho}: a vista ou a prancha dona dele já tem o desenho {igual_a}"
            ),
            Erro::RotacaoInvalida { objeto, campo } => write!(
                f,
                "{objeto}: a matriz de {campo} não é uma rotação (precisa ser ortonormal com determinante 1)"
            ),
            Erro::VaosProfundosDemais { movel, maximo } => write!(
                f,
                "móvel {movel}: a receita tem vãos divididos em mais de {maximo} níveis"
            ),
            Erro::SemTrechos { movel } => write!(
                f,
                "móvel {movel}: a receita não tem nenhum trecho (o mínimo é 1)"
            ),
            Erro::CantoInvalido { movel, motivo } => {
                write!(f, "móvel {movel}: canto inválido: {motivo}")
            }
            Erro::TrechosDemais {
                movel,
                quantidade,
                maximo,
            } => write!(
                f,
                "móvel {movel}: a receita tem {quantidade} trechos (o máximo é {maximo})"
            ),
            Erro::LarguraDoTrilhoPequena { objeto, campo } => write!(
                f,
                "{objeto}: o campo {campo} (largura do trilho) é menor que a largura que os \
                 planos pedem: (planos − 1) vezes a distância entre planos"
            ),
            Erro::FolhasForaDoLimite {
                movel,
                frente,
                quantidade,
                minimo,
                maximo,
            } => write!(
                f,
                "móvel {movel}: a frente de correr {frente} tem {quantidade} folhas (de {minimo} a {maximo})"
            ),
            Erro::CorrerSemFolhas { movel, frente } => write!(
                f,
                "móvel {movel}: a frente {frente} é de correr e não tem os dados das folhas"
            ),
            Erro::FolhasEmFrenteQueNaoCorre { movel, frente } => write!(
                f,
                "móvel {movel}: a frente {frente} não é de correr, mas tem dados de folhas de correr"
            ),
            Erro::LigacaoForaDaPortaDeCanto { movel, frente } => write!(
                f,
                "móvel {movel}: a frente {frente} tem dobradiça de ligação, mas só a porta de canto tem"
            ),
            Erro::FerragemDeAbrirEmCorrer {
                movel,
                frente,
                campo,
            } => write!(
                f,
                "móvel {movel}: a frente de correr {frente} não usa {campo} (dobradiça e pistão são de porta de abrir e de basculante)"
            ),
            Erro::ItemDeCorrerDeOutraRegra {
                movel,
                frente,
                campo,
                esperada,
            } => write!(
                f,
                "móvel {movel}: na frente de correr {frente}, o item de {campo} não tem regra de {esperada}"
            ),
            Erro::ItemDeCabideiroDeOutraRegra {
                movel,
                no,
                campo,
                esperada,
            } => write!(
                f,
                "móvel {movel}: no cabideiro do vão {no}, o item de {campo} não tem regra de {esperada}"
            ),
            Erro::CabideiroComOutroItem { movel, no } => write!(
                f,
                "móvel {movel}: o vão {no} tem cabideiro e outro item; o cabideiro só vai em vão vazio"
            ),
            Erro::TamponamentoNoCanto {
                movel,
                trecho,
                lado,
            } => write!(
                f,
                "móvel {movel}: {}",
                RecusaDoTamponamento::NoCanto {
                    trecho: *trecho,
                    lado: *lado
                }
            ),
            Erro::TamponamentoInferiorSemSuspenso { movel, trecho } => write!(
                f,
                "móvel {movel}: {}; tire-o antes de mudar a base",
                RecusaDoTamponamento::InferiorSemSuspenso { trecho: *trecho }
            ),
            Erro::TamponamentoAlturaNoCanto {
                movel,
                trecho,
                vizinho,
                lado,
            } => write!(
                f,
                "móvel {movel}: {}",
                RecusaDoTamponamento::AlturaNoCanto {
                    trecho: *trecho,
                    vizinho: *vizinho,
                    lado: *lado,
                }
            ),
            Erro::ArremateNoCanto {
                movel,
                trecho,
                lado,
            } => write!(
                f,
                "móvel {movel}: {}",
                RecusaDoArremate::NoCanto {
                    trecho: *trecho,
                    lado: *lado
                }
            ),
            Erro::ArremateCantoDiagonal { movel, trecho } => write!(
                f,
                "móvel {movel}: {}",
                RecusaDoArremate::CantoDiagonal { trecho: *trecho }
            ),
            Erro::ArremateAlturaNoCanto {
                movel,
                trecho,
                vizinho,
            } => write!(
                f,
                "móvel {movel}: {}",
                RecusaDoArremate::AlturaNoCanto {
                    trecho: *trecho,
                    vizinho: *vizinho,
                }
            ),
            Erro::UsinagemExtraNaoManual { objeto, campo } => write!(
                f,
                "{objeto}: a usinagem extra {campo} precisa ter origem manual"
            ),
            Erro::GeradaEmMovelLivre { objeto, movel } => write!(
                f,
                "{objeto} é gerada pela receita, mas o móvel {movel} não tem receita"
            ),
            Erro::UsinagemForaDaFerragem {
                objeto,
                campo,
                ferragem,
            } => write!(
                f,
                "{objeto}: a usinagem {campo} é da ferragem {ferragem}, que não une esta chapa"
            ),
            Erro::RecursoRepetido { objeto, igual_a } => write!(
                f,
                "{objeto} tem o mesmo conteúdo (hash) do recurso {igual_a}"
            ),
            Erro::RecursoNaoEImagem {
                objeto,
                campo,
                extensao,
            } => write!(
                f,
                "{objeto}: o campo {campo} cita um recurso .{extensao}, mas a imagem precisa ser png, jpg ou jpeg"
            ),
            Erro::EntidadeRepetida { desenho, entidade } => write!(
                f,
                "desenho 2D {desenho}: a entidade {entidade} aparece mais de uma vez"
            ),
            Erro::ReferenciaDeDesenhoInvalida {
                desenho,
                campo,
                entidade,
            } => write!(
                f,
                "desenho 2D {desenho}: {campo} aponta para a entidade {entidade}, que não está na mesma lista do desenho"
            ),
            Erro::CamadaAtualInvalida {
                desenho,
                nome,
                motivo,
            } => write!(
                f,
                "desenho 2D {desenho}: a camada atual {nome:?} não vale: {motivo}"
            ),
            Erro::RegistrosDesconexos { objeto } => write!(
                f,
                "os registros não se seguem: o estado de {objeto} depois do primeiro não é o estado antes do segundo"
            ),
            Erro::NoRepetido { movel, no } => {
                write!(f, "móvel {movel}: a receita usa o nó {no} mais de uma vez")
            }
            Erro::NoForaDoContador {
                movel,
                no,
                proximo_no,
            } => write!(
                f,
                "móvel {movel}: o nó {no} não é menor que o contador de nós da receita ({proximo_no})"
            ),
            Erro::NoDeVaoInexistente { movel, frente, no } => write!(
                f,
                "móvel {movel}: a frente {frente} cobre o nó {no}, que não é um vão do interior"
            ),
            Erro::FrenteCobreVaoDeOutroTrecho {
                movel,
                frente,
                no,
                trecho,
            } => write!(
                f,
                "móvel {movel}: a frente {frente} do trecho {} cobre o nó {no}, que é de outro trecho",
                crate::nome_do_trecho(*trecho)
            ),
            Erro::ChaveRepetida {
                movel,
                objeto,
                chave,
            } => write!(
                f,
                "móvel {movel}: {objeto} repete a chave da {chave} de outro objeto gerado"
            ),
            Erro::AjusteIncompativel {
                movel,
                indice,
                mudanca,
                alvo,
            } => write!(
                f,
                "móvel {movel}: o ajuste {indice} ({mudanca}) não serve para {alvo}"
            ),
            Erro::ParedeDeOutroAmbiente { movel, parede } => write!(
                f,
                "móvel {movel}: a parede {parede} em que ele encosta é de outro ambiente"
            ),
            Erro::NumeroDeMovelRepetido { movel, numero } => {
                write!(f, "móvel {movel}: o número {numero} já é de outro móvel")
            }
            Erro::NumeroDeMovelForaDoContador {
                movel,
                numero,
                proximo,
            } => write!(
                f,
                "móvel {movel}: o número {numero} não é menor que o contador de números de móvel ({proximo})"
            ),
            Erro::ParedeSemComprimento { objeto } => write!(
                f,
                "{objeto}: a parede tem comprimento zero (as pontas estão no mesmo ponto)"
            ),
            Erro::ReferenciaDoArquiteto { .. } => f.write_str(
                "o modelo do arquiteto não pode ser modificado: a conferência depende dele como chegou",
            ),
            Erro::ContadorDeMoveisZerado => write!(
                f,
                "dados do projeto: o contador de números de móvel precisa ser pelo menos 1"
            ),
            Erro::CodigoDeAmbienteRepetido { ambiente, codigo } => {
                write!(
                    f,
                    "ambiente {ambiente}: o código {codigo} já é de outro ambiente"
                )
            }
            Erro::CodigoDeAmbienteForaDoContador {
                ambiente,
                codigo,
                proximo,
            } => write!(
                f,
                "ambiente {ambiente}: o código {codigo} não é menor que o contador de códigos de ambiente ({proximo})"
            ),
            Erro::ContadorDeAmbientesZerado => write!(
                f,
                "dados do projeto: o contador de códigos de ambiente precisa ser pelo menos 1"
            ),
            Erro::NumeroDePecaRepetido { chapa, numero } => write!(
                f,
                "chapa {chapa}: o número de peça {numero} já é de outra chapa do móvel"
            ),
            Erro::NumeroDePecaForaDoContador {
                chapa,
                numero,
                proximo,
            } => write!(
                f,
                "chapa {chapa}: o número de peça {numero} não é menor que o contador de números de peça do móvel ({proximo})"
            ),
            Erro::ContadorDePecasZerado { movel } => write!(
                f,
                "móvel {movel}: o contador de números de peça precisa ser pelo menos 1"
            ),
            Erro::PecasPorUnidadeZero { objeto } => write!(
                f,
                "{objeto}: o número de peças por unidade do item de ferragem precisa ser pelo menos 1"
            ),
            Erro::VersaoDeFormato {
                encontrada,
                esperada,
            } => write!(
                f,
                "versão do formato {encontrada} diferente da que este programa abre ({esperada})"
            ),
            Erro::RegistroNaoConfere { objeto } => write!(
                f,
                "o registro não confere com o estado atual de {objeto}; nada foi alterado"
            ),
            Erro::Recusado(motivo) => write!(f, "operação recusada: {motivo}"),
        }
    }
}

impl std::error::Error for Erro {}
