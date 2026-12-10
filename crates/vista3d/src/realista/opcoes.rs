//! Opções do modo Realista e os dois níveis de qualidade.
//!
//! Todos os padrões são **determinísticos**: nada lê o relógio, nada sorteia sem semente. Os
//! valores abaixo são os que o programa usa; mudá-los muda a imagem, não o desempenho do
//! restante do programa.

use super::cascatas::CASCATAS_MAXIMAS;
use super::ceu::Ceu;
use super::luzes::Luz;
use super::sol::OpcoesSol;

/// Maior número de amostras do antisserrilhado por acúmulo.
pub const AMOSTRAS_AA_MAXIMAS: u32 = 16;

/// Qualidade de um quadro: o que custa tempo e memória.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QualidadeRealista {
    /// Lado de cada mapa de sombra, em texels (256 a 2048; o limite do dispositivo mais
    /// restritivo, o do Slint, é 2048).
    pub tamanho_sombra: u32,
    /// Cascatas de sombra (1 a 4).
    pub cascatas: u32,
    /// Raio do filtro PCF, em texels: 1 = 3x3, 2 = 5x5 (cada amostra já é bilinear).
    pub raio_pcf: u32,
    /// Quadros acumulados com deslocamentos subpixel fixos (Halton 2,3): 1 = sem acúmulo.
    pub amostras_antisserrilhado: u32,
    /// FXAA depois da curva de tom (útil com 1 amostra).
    pub fxaa: bool,
    /// Fatias do GTAO (direções por pixel).
    pub ao_fatias: u32,
    /// Passos por lado de cada fatia.
    pub ao_passos: u32,
    /// Lado das faces da cubemap do céu (potência de 2, 16 a 256).
    pub resolucao_ceu: u32,
    /// Alcance das cascatas de sombra que não depende do azimute da câmera: girar em órbita em
    /// torno do alvo não muda o tamanho do texel, e as bordas das sombras não saltam (ver
    /// [`super::cascatas::ConfigCascatas::alcance_estavel`]). Custa um texel de 1,8 a 3,7
    /// vezes maior que o do alcance justo (1,8 a 2 com o alvo na parede do fundo de uma sala, até
    /// 3,7 com a câmera perto de um móvel); a imagem final, que não gira, o desliga.
    pub alcance_estavel: bool,
    /// Lado (potência de 2, 64 a 2048) das texturas dos materiais. Cai sozinho até caber em
    /// [`orcamento_texturas_mib`](Self::orcamento_texturas_mib).
    pub lado_textura: u32,
    /// Teto da memória de GPU das texturas dos materiais (cor + normais, com mipmaps), em MiB.
    pub orcamento_texturas_mib: u32,
    /// Quantos spots (os mais intensos, com `sombra` ligada) projetam sombra; 0 desliga.
    pub sombras_spot: u32,
    /// Lado do mapa de sombra de cada spot, em texels (256 a 2048).
    pub tamanho_sombra_spot: u32,
    /// Espelhos planos com reflexo de verdade (a cena desenhada de novo, vista pelo espelho): os
    /// maiores visíveis; 0 desliga (os espelhos refletem só o céu).
    pub espelhos_planares: u32,
    /// Desenha os objetos pesados (decorações importadas) em níveis simplificados, escolhidos pelo
    /// tamanho na tela. **Só a navegação**: a imagem final e a exportação usam sempre a malha
    /// completa (o render é fiel ao modelo).
    pub simplificar_malhas: bool,
    /// Recorta pela pirâmide de visão (caixa de cada objeto) em todos os passes. Não muda a
    /// imagem (os testes comparam bytes); só poupa vértices. Existe para o teste e a bancada
    /// poderem desligar.
    pub recorte_pela_visao: bool,
    /// Quantas luzes (as mais intensas) entram no quadro, no máximo (1024 = sem limite além do
    /// geral).
    pub luzes_maximas: u32,
    /// Teto do raio do GTAO na tela, em pixels (0 = o normal, 0,3 da altura da imagem). Só o modo
    /// compatível usa: no normal mudaria os bytes da vista.
    pub teto_raio_ao_px: u32,
    /// Esta é uma qualidade de **imagem final** (a de [`QualidadeRealista::imagem_final`] ou uma
    /// derivada dela), não de navegação. Só o modo de compatibilidade lê: ele limita menos a
    /// imagem final (PCF 3x3, GTAO mantido, texturas e luzes maiores) do que a navegação. É um
    /// campo explícito, e não deduzido de `amostras_antisserrilhado`/`fxaa`, porque uma qualidade
    /// personalizada de 1 amostra sem FXAA não é por isso uma imagem final, e as opções efetivas
    /// (que no modo compatível mudam essas duas) aplicadas duas vezes dariam outro resultado.
    pub imagem_final: bool,
}

/// Máximo de luzes por quadro (o mesmo de [`super::luzes::MAX_LUZES`]).
pub const LUZES_NO_QUADRO: u32 = super::luzes::MAX_LUZES as u32;
/// Máximo de spots com sombra.
pub const SOMBRAS_SPOT_MAXIMAS: u32 = 4;
/// Máximo de espelhos planos por quadro.
pub const ESPELHOS_MAXIMOS: u32 = 2;

impl QualidadeRealista {
    /// **Navegação**: o que cabe em quadros interativos numa Intel UHD 620. Sombras de 1024 em 3
    /// cascatas, PCF 3x3, GTAO de 2 fatias de 4 passos, um quadro com FXAA, céu de 32 por face.
    pub const fn navegacao() -> Self {
        QualidadeRealista {
            tamanho_sombra: 1024,
            cascatas: 3,
            raio_pcf: 1,
            amostras_antisserrilhado: 1,
            fxaa: true,
            ao_fatias: 2,
            ao_passos: 4,
            resolucao_ceu: 32,
            alcance_estavel: true,
            lado_textura: 1024,
            orcamento_texturas_mib: 128,
            sombras_spot: 2,
            tamanho_sombra_spot: 512,
            espelhos_planares: 1,
            simplificar_malhas: true,
            recorte_pela_visao: true,
            luzes_maximas: LUZES_NO_QUADRO,
            teto_raio_ao_px: 0,
            imagem_final: false,
        }
    }

    /// **Imagem final**: sombras de 2048 em 4 cascatas, PCF 5x5, GTAO de 4 fatias de 8 passos,
    /// 4 quadros acumulados (antisserrilhado de 4 amostras, equivalente a um 4x de supersample
    /// sem precisar de uma textura de 4K), céu de 64 por face.
    pub const fn imagem_final() -> Self {
        QualidadeRealista {
            tamanho_sombra: 2048,
            cascatas: 4,
            raio_pcf: 2,
            amostras_antisserrilhado: 4,
            fxaa: false,
            ao_fatias: 4,
            ao_passos: 8,
            resolucao_ceu: 64,
            alcance_estavel: false,
            lado_textura: 2048,
            orcamento_texturas_mib: 384,
            sombras_spot: 4,
            tamanho_sombra_spot: 1024,
            espelhos_planares: 2,
            simplificar_malhas: false,
            recorte_pela_visao: true,
            luzes_maximas: LUZES_NO_QUADRO,
            teto_raio_ao_px: 0,
            imagem_final: true,
        }
    }

    /// Os mesmos valores com os limites impostos (tamanhos fora da faixa são trazidos para ela;
    /// `limite_textura` é `max_texture_dimension_2d` do dispositivo).
    pub fn validada(self, limite_textura: u32) -> Self {
        let potencia = |v: u32, minimo: u32, maximo: u32| {
            v.clamp(minimo, maximo).next_power_of_two().min(maximo)
        };
        QualidadeRealista {
            tamanho_sombra: potencia(self.tamanho_sombra, 256, 2048.min(limite_textura.max(256))),
            cascatas: self.cascatas.clamp(1, CASCATAS_MAXIMAS as u32),
            raio_pcf: self.raio_pcf.clamp(0, 3),
            amostras_antisserrilhado: self.amostras_antisserrilhado.clamp(1, AMOSTRAS_AA_MAXIMAS),
            fxaa: self.fxaa,
            ao_fatias: self.ao_fatias.clamp(1, 8),
            ao_passos: self.ao_passos.clamp(1, 16),
            resolucao_ceu: potencia(self.resolucao_ceu, 16, 256),
            alcance_estavel: self.alcance_estavel,
            lado_textura: potencia(self.lado_textura, 64, 2048.min(limite_textura.max(64))),
            orcamento_texturas_mib: self.orcamento_texturas_mib.clamp(8, 4096),
            sombras_spot: self.sombras_spot.min(SOMBRAS_SPOT_MAXIMAS),
            tamanho_sombra_spot: potencia(
                self.tamanho_sombra_spot,
                256,
                2048.min(limite_textura.max(256)),
            ),
            espelhos_planares: self.espelhos_planares.min(ESPELHOS_MAXIMOS),
            simplificar_malhas: self.simplificar_malhas,
            recorte_pela_visao: self.recorte_pela_visao,
            luzes_maximas: self.luzes_maximas.min(LUZES_NO_QUADRO),
            teto_raio_ao_px: self.teto_raio_ao_px.min(4096),
            imagem_final: self.imagem_final,
        }
    }
}

impl Default for QualidadeRealista {
    fn default() -> Self {
        Self::navegacao()
    }
}

/// Opções do modo Realista.
#[derive(Clone, Debug)]
pub struct OpcoesRealista {
    pub qualidade: QualidadeRealista,
    /// Sol: data, hora, lugar, norte do projeto, ou direção manual.
    pub sol: OpcoesSol,
    /// Céu: procedural (padrão), HDR embutido ou HDR de arquivo.
    pub ceu: Ceu,
    /// Multiplicador da luz de ambiente do céu (1 = física). A luz de ambiente não sabe se o
    /// ponto vê o céu ou uma parede (sem iluminação global): num **interior** fechado ela
    /// sobra, e vale baixar este fator (0,2 a 0,5) para o sol da janela mandar. O
    /// escurecimento local fica por conta do GTAO.
    pub intensidade_ceu: f32,
    /// Giro do HDR em graus, no sentido horário visto de cima.
    pub rotacao_ceu_graus: f64,
    /// Exposição em EV (ISO 100). Padrão 13, pensado para o céu procedural de dia visto de fora
    /// ou por uma janela: ao ar livre e ao sol pleno a regra do "sunny 16" dá EV 15; um interior
    /// com o sol entrando pela janela pede 12 a 13 (a cozinha de teste usa 12,5), e o HDR
    /// embutido fica bom perto de 11,5.
    pub exposicao_ev: f32,
    /// Liga o GTAO.
    pub oclusao_ambiente: bool,
    /// Escurecimento do GTAO (1 = o valor do modelo; 0 desliga; o desenho limita em 4).
    pub intensidade_ao: f32,
    /// Raio do GTAO, em mm.
    pub raio_ao_mm: f32,
    /// Alcance máximo das sombras do sol a partir da câmera, em mm.
    pub alcance_sombra_mm: f64,
    /// Luzes artificiais (pontual, spot, fita de LED; ver [`super::luzes`]). Ficam **aqui** e não na
    /// `CenaVista` porque a cena é refeita a cada edição do projeto e mexer numa luz (ou na hora)
    /// não deve refazer a geometria nem as texturas; quando as luzes passarem a ser gravadas no
    /// projeto, quem monta as opções as copia de lá.
    pub luzes: Vec<Luz>,
    /// Modo de compatibilidade (ver [`super::compat`]): `Automatico` liga só quando a placa não
    /// deixa desenhar em ponto flutuante.
    pub compatibilidade: ModoCompatibilidade,
    /// **Luz indireta** (fase B): com a câmera parada, o ambiente da fase A dá lugar ao céu visível
    /// e ao rebatimento traçados na GPU (ver [`super::indireta`]). Só na vista (a imagem final e
    /// a exportação não a usam no B2) e só onde a placa tem compute; ligada por padrão (B3 desempenho 2, M8: medida na UHD do Felipe; ver a spec).
    pub luz_indireta: bool,
    /// Teto de amostras por pixel da luz indireta (1 a 1024; o acúmulo para aí).
    pub amostras_indireta_maximas: u32,
    /// Em que resolução a luz indireta é traçada (B3 desempenho 2, P1): `Meia` traça um caminho por
    /// bloco 2 x 2 e reconstrói com um filtro guiado pela profundidade e pela normal do G-buffer
    /// cheio; `Cheia` é o de antes (um caminho por pixel).
    pub resolucao_da_indireta: ResolucaoDaIndireta,
    /// Rebatimentos do caminho de luz **na vista** (1 a 8; B3 desempenho 2, P2; 3 desde 2026-12-09,
    /// M8). A prévia usa 3 rebatimentos, o mesmo número da referência da CPU, por decisão do Felipe;
    /// continua uma opção separada para poder ser ajustada sem mexer na referência. A referência da
    /// CPU ([`OpcoesCaminho::default`](super::indireta::OpcoesCaminho)), a bancada `--gpu` e os testes
    /// GPU × CPU não dependem desta opção.
    pub rebatimentos_da_previa: u32,
    /// Relevo e rugosidade das **fotos** do catálogo (os mapas `relevo` e `rugosidade` dos
    /// materiais). Desligado, cada foto é só a cor, com a rugosidade neutra de antes (a imagem sai
    /// igual à de sem os mapas). Ver [`RELEVO_DAS_FOTOS_PADRAO`].
    pub relevo_das_fotos: bool,
}

/// O padrão de [`OpcoesRealista::relevo_das_fotos`]: **desligado**. Ligado, o relevo põe uma camada
/// de normais em cada foto com relevo, e essa memória a mais (+55,7 % das texturas na bancada com
/// 30 fotos; +40 MiB fixos na cena de 30 fotos na navegação) reprova a regra dos 10 % em qualquer
/// máquina, do mesmo jeito. O botão "Relevo das texturas" liga para quem quiser. Para ligar por
/// padrão, a regra precisa mudar (decisão humana); ver o relatório de correções do PR 5.
pub const RELEVO_DAS_FOTOS_PADRAO: bool = false;

/// Teto das amostras por pixel da luz indireta.
pub const AMOSTRAS_INDIRETA_MAXIMAS: u32 = 1024;

/// Rebatimentos da luz indireta na vista (a prévia). 3 por decisão do Felipe (2026-12-09), medida no
/// Vulkan (Intel UHD, cozinha 1080p meia resolução): 54,6 ms por passada contra 42,8 ms com 2 (+28 %).
pub const REBATIMENTOS_DA_PREVIA: u32 = 3;

/// Resolução em que a luz indireta é traçada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResolucaoDaIndireta {
    /// Um caminho por pixel.
    Cheia,
    /// Um caminho por bloco 2 x 2 (um quarto do trabalho e do acumulador), com reconstrução
    /// guiada na composição.
    Meia,
}

impl ResolucaoDaIndireta {
    /// O padrão da vista. **Trocar o padrão é esta linha** (a recomendação da revisão do PR 51 é
    /// `Meia`; a decisão é do Felipe).
    pub const PADRAO: Self = ResolucaoDaIndireta::Meia;

    /// O lado de um bloco em pixels cheios (1 ou 2).
    pub const fn fator(self) -> u32 {
        match self {
            ResolucaoDaIndireta::Cheia => 1,
            ResolucaoDaIndireta::Meia => 2,
        }
    }

    /// O tamanho do acumulador para um quadro de `largura x altura` (arredondado para cima).
    pub const fn tamanho_do_acumulador(self, largura: u32, altura: u32) -> (u32, u32) {
        let f = self.fator();
        (largura.div_ceil(f), altura.div_ceil(f))
    }

    /// O nome nos relatórios e nas opções da bancada.
    pub const fn nome(self) -> &'static str {
        match self {
            ResolucaoDaIndireta::Cheia => "cheia",
            ResolucaoDaIndireta::Meia => "meia",
        }
    }

    /// Lê `cheia` ou `meia` (qualquer caixa).
    pub fn do_texto(t: &str) -> Option<Self> {
        match t.trim().to_lowercase().as_str() {
            "cheia" => Some(ResolucaoDaIndireta::Cheia),
            "meia" => Some(ResolucaoDaIndireta::Meia),
            _ => None,
        }
    }
}

impl Default for ResolucaoDaIndireta {
    fn default() -> Self {
        Self::PADRAO
    }
}

/// Escolha do modo de compatibilidade (ver [`super::compat`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModoCompatibilidade {
    /// Liga sozinho se a placa não desenha em `Rgba16Float`/`R16Float`.
    #[default]
    Automatico,
    /// Nunca liga por escolha (continua valendo se a placa não deixa desenhar em float).
    Normal,
    /// Sempre ligado.
    Compativel,
}

impl Default for OpcoesRealista {
    fn default() -> Self {
        OpcoesRealista {
            qualidade: QualidadeRealista::navegacao(),
            sol: OpcoesSol::default(),
            ceu: Ceu::default(),
            intensidade_ceu: 1.0,
            rotacao_ceu_graus: 0.0,
            exposicao_ev: 13.0,
            oclusao_ambiente: true,
            intensidade_ao: 1.0,
            raio_ao_mm: 600.0,
            alcance_sombra_mm: 40_000.0,
            luzes: Vec::new(),
            compatibilidade: ModoCompatibilidade::Automatico,
            luz_indireta: true,
            amostras_indireta_maximas: AMOSTRAS_INDIRETA_MAXIMAS,
            resolucao_da_indireta: ResolucaoDaIndireta::PADRAO,
            rebatimentos_da_previa: REBATIMENTOS_DA_PREVIA,
            relevo_das_fotos: RELEVO_DAS_FOTOS_PADRAO,
        }
    }
}

impl OpcoesRealista {
    /// Os mesmos valores em qualidade de imagem final.
    pub fn para_imagem_final(mut self) -> Self {
        self.qualidade = QualidadeRealista::imagem_final();
        self
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_padroes_sao_validos_e_a_final_custa_mais_que_a_de_navegacao() {
        let n = QualidadeRealista::navegacao();
        let f = QualidadeRealista::imagem_final();
        assert_eq!(n.validada(2048), n);
        assert_eq!(f.validada(2048), f);
        assert!(f.tamanho_sombra > n.tamanho_sombra && f.cascatas > n.cascatas);
        assert!(f.amostras_antisserrilhado > n.amostras_antisserrilhado);
        assert_eq!(QualidadeRealista::default(), n);
    }

    #[test]
    fn o_padrao_liga_a_luz_indireta_em_meia_resolucao_e_3_rebatimentos() {
        // M8 (B3 desempenho 2): medida na UHD do Felipe (DX12, meia, 2 rebatimentos): ligada.
        // Prévia com 3 rebatimentos (decisão do Felipe, 2026-12-09): medida no Vulkan, 54,6 ms por passada.
        let o = OpcoesRealista::default();
        assert!(o.luz_indireta);
        assert_eq!(o.resolucao_da_indireta, ResolucaoDaIndireta::Meia);
        assert_eq!(o.rebatimentos_da_previa, 3);
        assert_eq!(o.rebatimentos_da_previa, REBATIMENTOS_DA_PREVIA);
        assert_eq!(o.amostras_indireta_maximas, AMOSTRAS_INDIRETA_MAXIMAS);
    }

    #[test]
    fn so_a_navegacao_usa_o_alcance_estavel_das_cascatas() {
        // A navegação gira em órbita e não pode ter as bordas das sombras saltando; a imagem
        // final não gira e usa o alcance justo (texel menor). Vale também depois de validar.
        assert!(QualidadeRealista::navegacao().alcance_estavel);
        assert!(
            QualidadeRealista::navegacao()
                .validada(2048)
                .alcance_estavel
        );
        assert!(!QualidadeRealista::imagem_final().alcance_estavel);
        assert!(OpcoesRealista::default().qualidade.alcance_estavel);
        assert!(
            !OpcoesRealista::default()
                .para_imagem_final()
                .qualidade
                .alcance_estavel
        );
    }

    #[test]
    fn valores_absurdos_sao_trazidos_para_a_faixa() {
        let q = QualidadeRealista {
            tamanho_sombra: 100_000,
            cascatas: 0,
            raio_pcf: 99,
            amostras_antisserrilhado: 0,
            fxaa: true,
            ao_fatias: 0,
            ao_passos: 1000,
            resolucao_ceu: 3,
            alcance_estavel: true,
            lado_textura: 100_000,
            orcamento_texturas_mib: 0,
            sombras_spot: 99,
            tamanho_sombra_spot: 5,
            espelhos_planares: 9,
            simplificar_malhas: true,
            recorte_pela_visao: true,
            luzes_maximas: 99_999,
            teto_raio_ao_px: 99_999,
            imagem_final: false,
        }
        .validada(2048);
        assert_eq!(q.espelhos_planares, ESPELHOS_MAXIMOS);
        assert_eq!((q.lado_textura, q.orcamento_texturas_mib), (2048, 8));
        assert_eq!(
            (q.sombras_spot, q.tamanho_sombra_spot),
            (SOMBRAS_SPOT_MAXIMAS, 256)
        );
        assert_eq!(q.tamanho_sombra, 2048);
        assert_eq!(
            (q.cascatas, q.raio_pcf, q.amostras_antisserrilhado),
            (1, 3, 1)
        );
        assert_eq!((q.ao_fatias, q.ao_passos, q.resolucao_ceu), (1, 16, 16));
        // Dispositivo com limite menor.
        let q = QualidadeRealista::imagem_final().validada(1024);
        assert_eq!(q.tamanho_sombra, 1024);
        // Não potência de dois vira a seguinte.
        let q = QualidadeRealista {
            tamanho_sombra: 1500,
            ..QualidadeRealista::navegacao()
        }
        .validada(2048);
        assert_eq!(q.tamanho_sombra, 2048);
    }
}
