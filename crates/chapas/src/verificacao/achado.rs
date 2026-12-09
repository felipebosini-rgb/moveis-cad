//! Tipos do resultado da verificação: [`Achado`], [`Codigo`], [`Nivel`] e o [`Contexto`] com o
//! que não está no projeto.

use std::fmt;

use modelo::{AvisoAceito, Id, Movel, Projeto, RefObjeto};

pub use crate::motor::ChavesPrevistas;

/// Gravidade de um achado.
///
/// - [`Nivel::Erro`] impede a exportação para o corte e nunca pode ser aceito.
/// - [`Nivel::Aviso`] pede confirmação ("ciente") do usuário.
/// - [`Nivel::Informacao`] só aparece na lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Nivel {
    Erro,
    Aviso,
    Informacao,
}

impl Nivel {
    /// Nome do nível, sem acento, estável.
    pub const fn as_str(self) -> &'static str {
        match self {
            Nivel::Erro => "erro",
            Nivel::Aviso => "aviso",
            Nivel::Informacao => "informacao",
        }
    }
}

/// Código fixo de uma verificação. **Os códigos nunca são reaproveitados**: uma verificação
/// que sair do programa deixa o seu código aposentado, e uma nova ganha o próximo número.
///
/// A ordem das variantes é a ordem da tabela "Verificações de fabricação" da especificação
/// (com as verificações acrescentadas depois no fim, `CH020` em diante) e também a ordem usada
/// para ordenar a saída.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Codigo {
    /// `CH001` (erro): peça maior que a chapa inteira, contando veio e refilo.
    PecaMaiorQueChapa,
    /// `CH002` (erro): furo, rasgo, rebaixo ou recorte que sai da peça, ou furo não passante
    /// que atravessa a espessura.
    UsinagemForaDaPeca,
    /// `CH003` (erro): duas usinagens que se sobrepõem na mesma peça.
    UsinagensSobrepostas,
    /// `CH004` (erro): furo de borda em chapa fina demais para o diâmetro.
    FuroDeBordaEmChapaFina,
    /// `CH005` (erro): ferragem sem as chapas que ela une, ou com regra que não serve à
    /// espessura.
    FerragemNaoServe,
    /// `CH006` (erro): rasgo mais estreito que o fundo que entra nele.
    RasgoMaisEstreitoQueFundo,
    /// `CH007` (erro): dobradiça que não serve à sobreposição da porta.
    DobradicaNaoServeASobreposicao,
    /// `CH008` (erro): corrediça mais comprida que a profundidade interna.
    CorredicaMaisCompridaQueAProfundidade,
    /// `CH009` (erro): peça com medida zero, negativa ou menor que o mínimo do fornecedor.
    MedidaDaPeca,
    /// `CH010` (aviso): furo a menos da distância mínima da borda da peça.
    FuroPertoDaBorda,
    /// `CH011` (aviso): prateleira com vão livre acima do limite do material.
    PrateleiraComVaoGrande,
    /// `CH012` (aviso): porta com menos dobradiças que a tabela pede para a altura.
    PortaComPoucasDobradicas,
    /// `CH013` (aviso): porta mais larga que o limite.
    PortaLarga,
    /// `CH014` (aviso): frentes vizinhas com veio em sentidos diferentes.
    FrentesComVeioDiferente,
    /// `CH015` (aviso): borda à vista sem fita.
    BordaAVistaSemFita,
    /// `CH016` (aviso): chapas do mesmo móvel que se atravessam.
    ChapasSeAtravessam,
    /// `CH017` (aviso): ajuste manual órfão.
    AjusteOrfao,
    /// `CH018` (informação): material ou ferragem com revisão antiga em relação ao catálogo.
    RevisaoAntigaNoCatalogo,
    /// `CH019` (informação): móvel gerado por outra versão do motor (anterior, ou mais nova
    /// que a do programa).
    MovelDeMotorAntigo,
    /// `CH020` (erro): junção estrutural da caixa prevista pela receita sem nenhuma ferragem
    /// de junção gravada.
    JuncaoSemFerragem,
    /// `CH021` (erro): porta sem nenhuma dobradiça, ou cuja altura a tabela da dobradiça não
    /// cobre.
    PortaSemDobradica,
    /// `CH022` (erro): lateral de gaveta sem corrediça.
    GavetaSemCorredica,
    /// `CH023` (erro): ferragem que as regras colocam e que não está no projeto, sem ajuste
    /// que a suprima.
    FerragemPrevistaAusente,
    /// `CH024` (erro): receita que gera peças sobrepostas (itens incompatíveis no mesmo vão,
    /// frente sobre gaveteiro, duas frentes sobre o mesmo vão).
    ReceitaComConflito,
    /// `CH025` (erro): suporte de prateleira fora da projeção da prateleira.
    SuporteForaDaPrateleira,
    /// `CH026` (erro): a receita pede uma peça ou ferragem que o motor não pôde gerar (uma
    /// pendência de "não foi gerado" que nenhum erro mais específico mostra).
    ReceitaNaoGerada,
    /// `CH027` (erro): o móvel foi alterado (receita, ajustes, peças geradas) e não foi
    /// recalculado: o projeto não bate com o que a receita gera.
    MovelNaoRecalculado,
    /// `CH028` (aviso): o vão do cabideiro é largo demais para o tubo sem apoio (pode flechar).
    CabideiroSemApoio,
    /// `CH029` (aviso): o vão do cabideiro é raso ou baixo demais para o cabideiro.
    CabideiroSemEspaco,
    /// `CH030` (aviso): o cabideiro não tem suporte: o tubo não fica preso nas laterais.
    CabideiroSemSuporte,
    /// `CH031` (aviso): a lateral está marcada à vista, mas o tamponamento do mesmo lado a cobre:
    /// a fita dela fica escondida.
    LateralAVistaComTamponamento,
    /// `CH032` (aviso): arremate lateral (esquerdo ou direito) que fecha folga maior que 150 mm: a
    /// régua larga empena. O superior não tem esse aviso.
    ArremateLateralLargo,
    /// `CH033` (aviso): a folga do arremate é menor que a espessura da chapa e o retorno é pedido:
    /// o retorno não cabe entre o móvel e a parede (ou o teto), então sai sem retorno.
    ArremateSemRetorno,
}

impl Codigo {
    /// Todos os códigos, na ordem da tabela.
    pub const TODOS: [Codigo; 33] = [
        Codigo::PecaMaiorQueChapa,
        Codigo::UsinagemForaDaPeca,
        Codigo::UsinagensSobrepostas,
        Codigo::FuroDeBordaEmChapaFina,
        Codigo::FerragemNaoServe,
        Codigo::RasgoMaisEstreitoQueFundo,
        Codigo::DobradicaNaoServeASobreposicao,
        Codigo::CorredicaMaisCompridaQueAProfundidade,
        Codigo::MedidaDaPeca,
        Codigo::FuroPertoDaBorda,
        Codigo::PrateleiraComVaoGrande,
        Codigo::PortaComPoucasDobradicas,
        Codigo::PortaLarga,
        Codigo::FrentesComVeioDiferente,
        Codigo::BordaAVistaSemFita,
        Codigo::ChapasSeAtravessam,
        Codigo::AjusteOrfao,
        Codigo::RevisaoAntigaNoCatalogo,
        Codigo::MovelDeMotorAntigo,
        Codigo::JuncaoSemFerragem,
        Codigo::PortaSemDobradica,
        Codigo::GavetaSemCorredica,
        Codigo::FerragemPrevistaAusente,
        Codigo::ReceitaComConflito,
        Codigo::SuporteForaDaPrateleira,
        Codigo::ReceitaNaoGerada,
        Codigo::MovelNaoRecalculado,
        Codigo::CabideiroSemApoio,
        Codigo::CabideiroSemEspaco,
        Codigo::CabideiroSemSuporte,
        Codigo::LateralAVistaComTamponamento,
        Codigo::ArremateLateralLargo,
        Codigo::ArremateSemRetorno,
    ];

    /// O código em texto (`"CH001"`), gravado nos avisos aceitos.
    pub const fn as_str(self) -> &'static str {
        match self {
            Codigo::PecaMaiorQueChapa => "CH001",
            Codigo::UsinagemForaDaPeca => "CH002",
            Codigo::UsinagensSobrepostas => "CH003",
            Codigo::FuroDeBordaEmChapaFina => "CH004",
            Codigo::FerragemNaoServe => "CH005",
            Codigo::RasgoMaisEstreitoQueFundo => "CH006",
            Codigo::DobradicaNaoServeASobreposicao => "CH007",
            Codigo::CorredicaMaisCompridaQueAProfundidade => "CH008",
            Codigo::MedidaDaPeca => "CH009",
            Codigo::FuroPertoDaBorda => "CH010",
            Codigo::PrateleiraComVaoGrande => "CH011",
            Codigo::PortaComPoucasDobradicas => "CH012",
            Codigo::PortaLarga => "CH013",
            Codigo::FrentesComVeioDiferente => "CH014",
            Codigo::BordaAVistaSemFita => "CH015",
            Codigo::ChapasSeAtravessam => "CH016",
            Codigo::AjusteOrfao => "CH017",
            Codigo::RevisaoAntigaNoCatalogo => "CH018",
            Codigo::MovelDeMotorAntigo => "CH019",
            Codigo::JuncaoSemFerragem => "CH020",
            Codigo::PortaSemDobradica => "CH021",
            Codigo::GavetaSemCorredica => "CH022",
            Codigo::FerragemPrevistaAusente => "CH023",
            Codigo::ReceitaComConflito => "CH024",
            Codigo::SuporteForaDaPrateleira => "CH025",
            Codigo::ReceitaNaoGerada => "CH026",
            Codigo::MovelNaoRecalculado => "CH027",
            Codigo::CabideiroSemApoio => "CH028",
            Codigo::CabideiroSemEspaco => "CH029",
            Codigo::CabideiroSemSuporte => "CH030",
            Codigo::LateralAVistaComTamponamento => "CH031",
            Codigo::ArremateLateralLargo => "CH032",
            Codigo::ArremateSemRetorno => "CH033",
        }
    }

    /// O código a partir do texto, se existir.
    pub fn de_texto(texto: &str) -> Option<Codigo> {
        Codigo::TODOS.into_iter().find(|c| c.as_str() == texto)
    }

    /// O nível fixo da verificação.
    pub const fn nivel(self) -> Nivel {
        match self {
            Codigo::PecaMaiorQueChapa
            | Codigo::UsinagemForaDaPeca
            | Codigo::UsinagensSobrepostas
            | Codigo::FuroDeBordaEmChapaFina
            | Codigo::FerragemNaoServe
            | Codigo::RasgoMaisEstreitoQueFundo
            | Codigo::DobradicaNaoServeASobreposicao
            | Codigo::CorredicaMaisCompridaQueAProfundidade
            | Codigo::MedidaDaPeca
            | Codigo::JuncaoSemFerragem
            | Codigo::PortaSemDobradica
            | Codigo::GavetaSemCorredica
            | Codigo::FerragemPrevistaAusente
            | Codigo::ReceitaComConflito
            | Codigo::SuporteForaDaPrateleira
            | Codigo::ReceitaNaoGerada
            | Codigo::MovelNaoRecalculado => Nivel::Erro,
            Codigo::FuroPertoDaBorda
            | Codigo::PrateleiraComVaoGrande
            | Codigo::PortaComPoucasDobradicas
            | Codigo::PortaLarga
            | Codigo::FrentesComVeioDiferente
            | Codigo::BordaAVistaSemFita
            | Codigo::ChapasSeAtravessam
            | Codigo::AjusteOrfao
            | Codigo::CabideiroSemApoio
            | Codigo::CabideiroSemEspaco
            | Codigo::CabideiroSemSuporte
            | Codigo::LateralAVistaComTamponamento
            | Codigo::ArremateLateralLargo
            | Codigo::ArremateSemRetorno => Nivel::Aviso,
            Codigo::RevisaoAntigaNoCatalogo | Codigo::MovelDeMotorAntigo => Nivel::Informacao,
        }
    }

    /// Título curto da verificação, para legenda e filtro na lista.
    pub const fn titulo(self) -> &'static str {
        match self {
            Codigo::PecaMaiorQueChapa => "Peça maior que a chapa",
            Codigo::UsinagemForaDaPeca => "Usinagem fora da peça",
            Codigo::UsinagensSobrepostas => "Usinagens sobrepostas",
            Codigo::FuroDeBordaEmChapaFina => "Furo de borda em chapa fina",
            Codigo::FerragemNaoServe => "Ferragem sem chapas ou com regra que não serve",
            Codigo::RasgoMaisEstreitoQueFundo => "Rasgo mais estreito que o fundo",
            Codigo::DobradicaNaoServeASobreposicao => "Dobradiça não serve à sobreposição",
            Codigo::CorredicaMaisCompridaQueAProfundidade => "Corrediça mais comprida que o vão",
            Codigo::MedidaDaPeca => "Medida da peça inválida",
            Codigo::FuroPertoDaBorda => "Furo perto da borda",
            Codigo::PrateleiraComVaoGrande => "Prateleira com vão grande",
            Codigo::PortaComPoucasDobradicas => "Porta com poucas dobradiças",
            Codigo::PortaLarga => "Porta larga",
            Codigo::FrentesComVeioDiferente => "Frentes com veio diferente",
            Codigo::BordaAVistaSemFita => "Borda à vista sem fita",
            Codigo::ChapasSeAtravessam => "Chapas que se atravessam",
            Codigo::AjusteOrfao => "Ajuste manual órfão",
            Codigo::RevisaoAntigaNoCatalogo => "Revisão antiga no catálogo",
            Codigo::MovelDeMotorAntigo => "Móvel de outra versão do motor",
            Codigo::JuncaoSemFerragem => "Junção sem ferragem",
            Codigo::PortaSemDobradica => "Porta sem dobradiça",
            Codigo::GavetaSemCorredica => "Gaveta sem corrediça",
            Codigo::FerragemPrevistaAusente => "Ferragem prevista ausente",
            Codigo::ReceitaComConflito => "Receita com peças em conflito",
            Codigo::SuporteForaDaPrateleira => "Suporte fora da prateleira",
            Codigo::ReceitaNaoGerada => "Peça ou ferragem da receita não gerada",
            Codigo::MovelNaoRecalculado => "Móvel alterado e não recalculado",
            Codigo::CabideiroSemApoio => "Cabideiro sem apoio",
            Codigo::CabideiroSemEspaco => "Cabideiro sem espaço",
            Codigo::CabideiroSemSuporte => "Cabideiro sem suporte",
            Codigo::LateralAVistaComTamponamento => "Lateral à vista com tamponamento",
            Codigo::ArremateLateralLargo => "Arremate lateral largo",
            Codigo::ArremateSemRetorno => "Arremate sem retorno",
        }
    }
}

impl fmt::Display for Codigo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Um achado da verificação.
///
/// A mensagem diz o que está errado e o que fazer, com as medidas no texto. `objetos` são as
/// peças envolvidas, para a interface selecionar ao clicar. A [`impressao`](Self::impressao)
/// identifica o estado dessas peças: se uma delas mudar, a impressão muda e um aviso aceito
/// volta (ver [`aviso_aceito_de`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Achado {
    pub codigo: Codigo,
    pub nivel: Nivel,
    /// O móvel a que o achado pertence; `None` para achados do projeto como um todo.
    pub movel: Option<Id<Movel>>,
    /// Peças envolvidas, em ordem determinística e sem repetição.
    pub objetos: Vec<RefObjeto>,
    pub mensagem: String,
    /// Impressão digital (FNV-1a de 64 bits) do código e do conteúdo serializado das peças
    /// envolvidas.
    pub impressao: u64,
    /// `true` se o projeto tem um [`AvisoAceito`] que bate com este achado. Só avisos podem
    /// ser aceitos: erro e informação saem sempre com `false`.
    pub aceito: bool,
}

/// Se o projeto pode ser exportado para o corte: nenhum achado de nível [`Nivel::Erro`].
pub fn pode_exportar(achados: &[Achado]) -> bool {
    achados.iter().all(|a| a.nivel != Nivel::Erro)
}

/// Os avisos que o usuário ainda não marcou como "ciente".
pub fn pendentes_de_ciencia(achados: &[Achado]) -> Vec<&Achado> {
    achados
        .iter()
        .filter(|a| a.nivel == Nivel::Aviso && !a.aceito)
        .collect()
}

/// O [`AvisoAceito`] que registra o "ciente" do usuário para este achado, a ser gravado numa
/// transação. `None` se o achado não é um aviso: erro nunca é aceitável e informação não pede
/// ciência.
pub fn aviso_aceito_de(achado: &Achado) -> Option<AvisoAceito> {
    if achado.nivel != Nivel::Aviso {
        return None;
    }
    Some(AvisoAceito {
        codigo: achado.codigo.as_str().to_owned(),
        objetos: achado.objetos.clone(),
        impressao: achado.impressao,
    })
}

/// O que as verificações que comparam o projeto com a receita (ajuste órfão `CH017`, junção sem
/// ferragem `CH020`, ferragem prevista ausente `CH023`, receita que não pôde ser gerada
/// `CH026`, móvel alterado e não recalculado `CH027`) precisam do motor de geração: dado um
/// móvel com receita, o que ela gera com os ajustes do móvel (ver [`ChavesPrevistas`]).
///
/// O motor implementa este traço ([`PrevisaoDoMotor`](crate::motor::PrevisaoDoMotor), a do
/// contexto padrão); nos testes usa-se uma implementação falsa.
pub trait PrevisaoDeChaves {
    /// As chaves previstas, ou `None` se não for possível prever. Num móvel da versão atual do
    /// motor, `None` (ou a previsão com `erro_geracao`) vira o erro `CH026`: o que depende da
    /// previsão não pôde ser avaliado, e isso não passa em silêncio. Recebe o projeto porque a geração consulta o
    /// catálogo gravado nele (materiais e itens de ferragem) e o compara com o que o móvel tem.
    /// Só é chamada para móvel com receita.
    fn prever(&self, projeto: &Projeto, id: Id<Movel>, movel: &Movel) -> Option<ChavesPrevistas>;
}

/// A revisão atual de cada item no catálogo da empresa, para a informação de revisão antiga.
pub trait RevisoesDoCatalogo {
    /// Revisão atual do material com este código, se ele existir no catálogo.
    fn revisao_do_material(&self, codigo: &str) -> Option<u32>;
    /// Revisão atual da ferragem com este código, se ela existir no catálogo.
    fn revisao_da_ferragem(&self, codigo: &str) -> Option<u32>;
}

/// O que a verificação usa e que não está no projeto.
///
/// [`Contexto::novo`] e `Default` já trazem a previsão do motor
/// ([`PrevisaoDoMotor`](crate::motor::PrevisaoDoMotor)): não há contexto sem previsão, porque
/// sem ela os erros que comparam o projeto com a receita (`CH020`, `CH023`, `CH026`, `CH027`)
/// não seriam avaliados e a exportação seria liberada em silêncio. Quem quiser outra (testes)
/// troca com [`Contexto::com_previsao`].
#[derive(Clone, Copy)]
pub struct Contexto<'a> {
    /// Previsão do que a receita gera. A do motor, a não ser que quem chama a troque; uma
    /// previsão que devolve `None` num móvel da versão atual do motor dá o erro `CH026` nele
    /// (e não avalia `CH017`, `CH020`, `CH023` nem `CH027`).
    pub previsao: &'a dyn PrevisaoDeChaves,
    /// Revisões do catálogo. Sem ele, a informação de revisão antiga não é avaliada.
    pub catalogo: Option<&'a dyn RevisoesDoCatalogo>,
    /// Versão atual do motor, para a informação de móvel gerado por versão anterior.
    pub versao_motor: u32,
}

impl Default for Contexto<'_> {
    fn default() -> Self {
        Contexto {
            previsao: &crate::motor::PREVISAO_DO_MOTOR,
            catalogo: None,
            versao_motor: crate::VERSAO_MOTOR,
        }
    }
}

impl<'a> Contexto<'a> {
    /// Contexto com a previsão do motor, sem catálogo da empresa e com a versão atual do motor.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Troca a previsão do motor por outra (testes).
    #[must_use]
    pub fn com_previsao(mut self, previsao: &'a dyn PrevisaoDeChaves) -> Self {
        self.previsao = previsao;
        self
    }

    /// Acrescenta as revisões do catálogo.
    #[must_use]
    pub fn com_catalogo(mut self, catalogo: &'a dyn RevisoesDoCatalogo) -> Self {
        self.catalogo = Some(catalogo);
        self
    }

    /// Troca a versão atual do motor.
    #[must_use]
    pub fn com_versao_motor(mut self, versao: u32) -> Self {
        self.versao_motor = versao;
        self
    }
}

impl fmt::Debug for Contexto<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Contexto")
            .field("previsao", &"dyn PrevisaoDeChaves")
            .field("catalogo", &self.catalogo.is_some())
            .field("versao_motor", &self.versao_motor)
            .finish()
    }
}
