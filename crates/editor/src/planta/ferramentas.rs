//! Os botões da barra de ferramentas da planta. Cada um é um [`Verbo`]: o botão e a linha de
//! comando passam pelo **mesmo caminho** ([`Planta::acionar`](super::Planta::acionar) escreve o
//! apelido na linha de comando como se o usuário o tivesse digitado).

use cad2d::comandos::NomeDoComando as N;

use super::verbos::Verbo;

/// Uma ferramenta da barra: o texto do botão, o nome lógico do ícone, o atalho digitável e se
/// precisa de seleção para estar habilitada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ferramenta2D {
    Linha,
    Polilinha,
    Circulo,
    Arco,
    Retangulo,
    Texto,
    CotaLinear,
    CotaAlinhada,
    Hachura,
    Mover,
    Copiar,
    Girar,
    Escalar,
    Espelhar,
    Esticar,
    Deslocar,
    Aparar,
    Estender,
    Concordar,
    Chanfrar,
    Unir,
    Quebrar,
    Alongar,
    Explodir,
    Apagar,
    Arranjo,
    ParaFrente,
    ParaTras,
    IgualarPropriedades,
    Camada,
    Cor,
    TipoDeLinha,
    Desfazer,
    Refazer,
    SelecionarTudo,
    Zoom,
    Pan,
    Parede,
    Abertura,
    PontoDeInstalacao,
    Comanda,
    Ligar,
}

impl Ferramenta2D {
    /// Todas, na ordem em que a barra as mostra.
    pub const TODAS: &'static [Ferramenta2D] = &[
        Ferramenta2D::Linha,
        Ferramenta2D::Polilinha,
        Ferramenta2D::Circulo,
        Ferramenta2D::Arco,
        Ferramenta2D::Retangulo,
        Ferramenta2D::Texto,
        Ferramenta2D::CotaLinear,
        Ferramenta2D::CotaAlinhada,
        Ferramenta2D::Hachura,
        Ferramenta2D::Mover,
        Ferramenta2D::Copiar,
        Ferramenta2D::Girar,
        Ferramenta2D::Escalar,
        Ferramenta2D::Espelhar,
        Ferramenta2D::Esticar,
        Ferramenta2D::Deslocar,
        Ferramenta2D::Aparar,
        Ferramenta2D::Estender,
        Ferramenta2D::Concordar,
        Ferramenta2D::Chanfrar,
        Ferramenta2D::Unir,
        Ferramenta2D::Quebrar,
        Ferramenta2D::Alongar,
        Ferramenta2D::Explodir,
        Ferramenta2D::Apagar,
        Ferramenta2D::Arranjo,
        Ferramenta2D::ParaFrente,
        Ferramenta2D::ParaTras,
        Ferramenta2D::IgualarPropriedades,
        Ferramenta2D::Camada,
        Ferramenta2D::Cor,
        Ferramenta2D::TipoDeLinha,
        Ferramenta2D::Desfazer,
        Ferramenta2D::Refazer,
        Ferramenta2D::SelecionarTudo,
        Ferramenta2D::Zoom,
        Ferramenta2D::Pan,
        Ferramenta2D::Parede,
        Ferramenta2D::Abertura,
        Ferramenta2D::PontoDeInstalacao,
        Ferramenta2D::Comanda,
        Ferramenta2D::Ligar,
    ];

    /// O verbo que o botão roda.
    pub fn verbo(self) -> Verbo {
        use Ferramenta2D as F;
        match self {
            F::Linha => Verbo::Cad(N::Linha),
            F::Polilinha => Verbo::Cad(N::Polilinha),
            F::Circulo => Verbo::Cad(N::Circulo),
            F::Arco => Verbo::Cad(N::Arco),
            F::Retangulo => Verbo::Cad(N::Retangulo),
            F::Texto => Verbo::Cad(N::Texto),
            F::CotaLinear => Verbo::Cad(N::CotaLinear),
            F::CotaAlinhada => Verbo::Cad(N::CotaAlinhada),
            F::Hachura => Verbo::Cad(N::Hachura),
            F::Mover => Verbo::Cad(N::Mover),
            F::Copiar => Verbo::Cad(N::Copiar),
            F::Girar => Verbo::Cad(N::Girar),
            F::Escalar => Verbo::Cad(N::Escalar),
            F::Espelhar => Verbo::Cad(N::Espelhar),
            F::Esticar => Verbo::Cad(N::Esticar),
            F::Deslocar => Verbo::Cad(N::Deslocar),
            F::Aparar => Verbo::Cad(N::Aparar),
            F::Estender => Verbo::Cad(N::Estender),
            F::Concordar => Verbo::Cad(N::Concordar),
            F::Chanfrar => Verbo::Cad(N::Chanfrar),
            F::Unir => Verbo::Cad(N::Unir),
            F::Quebrar => Verbo::Cad(N::Quebrar),
            F::Alongar => Verbo::Cad(N::Alongar),
            F::Explodir => Verbo::Cad(N::Explodir),
            F::Apagar => Verbo::Cad(N::Apagar),
            F::Arranjo => Verbo::Array,
            F::ParaFrente => Verbo::ParaFrente,
            F::ParaTras => Verbo::ParaTras,
            F::IgualarPropriedades => Verbo::Cad(N::IgualarPropriedades),
            F::Camada => Verbo::Cad(N::MudarCamada),
            F::Cor => Verbo::Cad(N::MudarCor),
            F::TipoDeLinha => Verbo::Cad(N::MudarTipoDeLinha),
            F::Desfazer => Verbo::Desfazer,
            F::Refazer => Verbo::Refazer,
            F::SelecionarTudo => Verbo::SelecionarTudo,
            F::Zoom => Verbo::Zoom,
            F::Pan => Verbo::Pan,
            F::Parede => Verbo::Parede,
            F::Abertura => Verbo::Abertura,
            F::PontoDeInstalacao => Verbo::PontoDeInstalacao,
            F::Comanda => Verbo::Comanda,
            F::Ligar => Verbo::Ligar,
        }
    }

    /// O texto do botão, em pt-BR.
    pub fn rotulo(self) -> &'static str {
        use Ferramenta2D as F;
        match self {
            F::CotaLinear => "Cota linear",
            F::CotaAlinhada => "Cota alinhada",
            F::Arranjo => "Arranjo",
            F::ParaFrente => "Para a frente",
            F::ParaTras => "Para trás",
            F::Camada => "Camada",
            F::Cor => "Cor",
            F::TipoDeLinha => "Tipo de linha",
            F::SelecionarTudo => "Selecionar tudo",
            F::Pan => "Deslocar vista",
            F::Zoom => "Zoom",
            F::Parede => "Parede",
            F::Abertura => "Abertura",
            F::PontoDeInstalacao => "Ponto de instalação",
            F::IgualarPropriedades => "Igualar propriedades",
            _ => self.verbo().nome(),
        }
    }

    /// O nome lógico do ícone (a tela escolhe o desenho; o nome não muda com o tema).
    pub fn icone(self) -> &'static str {
        use Ferramenta2D as F;
        match self {
            F::Linha => "linha",
            F::Polilinha => "polilinha",
            F::Circulo => "circulo",
            F::Arco => "arco",
            F::Retangulo => "retangulo",
            F::Texto => "texto",
            F::CotaLinear => "cota-linear",
            F::CotaAlinhada => "cota-alinhada",
            F::Hachura => "hachura",
            F::Mover => "mover",
            F::Copiar => "copiar",
            F::Girar => "girar",
            F::Escalar => "escalar",
            F::Espelhar => "espelhar",
            F::Esticar => "esticar",
            F::Deslocar => "deslocar",
            F::Aparar => "aparar",
            F::Estender => "estender",
            F::Concordar => "concordar",
            F::Chanfrar => "chanfrar",
            F::Unir => "unir",
            F::Quebrar => "quebrar",
            F::Alongar => "alongar",
            F::Explodir => "explodir",
            F::Apagar => "apagar",
            F::Arranjo => "arranjo",
            F::ParaFrente => "para-frente",
            F::ParaTras => "para-tras",
            F::IgualarPropriedades => "igualar",
            F::Camada => "camada",
            F::Cor => "cor",
            F::TipoDeLinha => "tipo-de-linha",
            F::Desfazer => "desfazer",
            F::Refazer => "refazer",
            F::SelecionarTudo => "selecionar-tudo",
            F::Zoom => "zoom",
            F::Pan => "pan",
            F::Parede => "parede",
            F::Abertura => "abertura",
            F::PontoDeInstalacao => "ponto-de-instalacao",
            F::Comanda => "comanda",
            F::Ligar => "ligar",
        }
    }

    /// O atalho digitável (o apelido do AutoCAD), que o botão escreve na linha de comando.
    pub fn atalho(self) -> &'static str {
        self.verbo().apelido()
    }

    /// A ferramenta só faz sentido com objetos selecionados (o botão fica apagado sem seleção).
    /// Os comandos que pedem a seleção depois (`MOVE` sem seleção prévia) continuam valendo pela
    /// linha de comando; o botão só apaga para não parecer que "não faz nada".
    pub fn precisa_de_selecao(self) -> bool {
        use Ferramenta2D as F;
        matches!(
            self,
            F::Mover
                | F::Copiar
                | F::Girar
                | F::Escalar
                | F::Espelhar
                | F::Esticar
                | F::Unir
                | F::Explodir
                | F::Apagar
                | F::Arranjo
                | F::ParaFrente
                | F::ParaTras
                | F::Camada
                | F::Cor
                | F::TipoDeLinha
        )
    }

    /// A ferramenta de uma ferramenta pelo atalho digitável (o inverso de [`Self::atalho`]).
    pub fn do_atalho(texto: &str) -> Option<Ferramenta2D> {
        let super::verbos::Analise::Comando { verbo, .. } = super::verbos::analisar(texto) else {
            return None;
        };
        Self::TODAS.iter().copied().find(|f| f.verbo() == verbo)
    }
}
