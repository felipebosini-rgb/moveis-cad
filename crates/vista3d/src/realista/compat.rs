//! O **modo de compatibilidade** do Realista: para drivers antigos, GPUs fracas e o navegador
//! (WebGL2).
//!
//! # O que muda
//!
//! Com o modo ligado, o Realista desenha com as opções efetivas de [`efetivas`] (as do usuário
//! com estes limites; o resto fica como está):
//!
//! - **Sombra do sol mais simples**: 1 cascata, mapa de até 1024, PCF de 1 amostra (navegação) ou
//!   3x3 (imagem final).
//! - **Sem reflexo planar**: os espelhos refletem só o céu (IBL, como um metal liso); sem sombra de
//!   spot.
//! - **Luzes limitadas** às [`LUZES_MAXIMAS`] mais intensas (navegação) ou [`LUZES_MAXIMAS_FINAL`].
//! - **Sem GTAO na navegação.** Na imagem final o GTAO fica, com o raio na tela limitado a
//!   [`TETO_DO_RAIO_AO_PX`] pixels (o normal é 0,3 da altura da imagem): a margem das imagens em
//!   blocos deixa de crescer com a altura e a restrição de altura com textura de 2048 (R6 do
//!   PR 3) some. Isto **só vale no modo compatível**, para não mudar os bytes do modo normal.
//! - **Texturas menores** (512 na navegação) e céu de 16 por face na navegação.
//! - **Alvos de 8 bits** quando a placa não deixa desenhar em ponto flutuante (ver abaixo).
//!
//! As malhas simplificadas (níveis) e o recorte pela visão **não** fazem parte do modo (valem
//! sempre; é o que mais ajuda uma GPU fraca).
//!
//! # Escolha
//!
//! [`ModoCompatibilidade::Automatico`] (padrão) liga o modo quando a placa **não** deixa desenhar
//! em `Rgba16Float` ou `R16Float` (consultado com `adapter.get_texture_format_features(f)
//! .allowed_usages` quando o programa tem o adaptador, [`Capacidades::do_adaptador`]; com só o
//! dispositivo, [`Capacidades::do_dispositivo`] testa criando uma textura de 1 x 1 sob um escopo
//! de erro, o que vale nos backends nativos; no navegador o escopo só resolve depois e o programa
//! deve usar o adaptador). `Normal` e `Compativel` forçam. A opção está em
//! [`OpcoesRealista::compatibilidade`](super::OpcoesRealista::compatibilidade) e no menu do Realista
//! do app.
//!
//! **"Intel de antes de 2018" não é detectada.** O nome e o ID do adaptador não são confiáveis para
//! isso: as tabelas de ID por geração mudam entre DX12, Vulkan e Mesa, e a própria UHD 620 (a placa
//! de referência do produto) é de 2017 e roda o modo normal. Quem tem uma Intel antiga e quadros
//! lentos liga o modo à mão.
//!
//! # Alvos de 8 bits
//!
//! Sem `Rgba16Float` renderizável, o buffer de cor HDR e o acumulado viram `Rgba8UnormSrgb` e o
//! acúmulo de quadros some (1 amostra com FXAA). O sombreamento passa a **aplicar a curva de tom
//! AgX na própria saída** (o buffer de 8 bits guarda luz linear já em 0..1, codificada em sRGB pelo
//! hardware, sem faixas nas sombras), o passe de tom só copia, e o vidro filtra e soma depois da
//! curva (aproximação: a multiplicação do filtro não comuta com a curva). Sem `R16Float`
//! renderizável, o GTAO usa `R8Unorm`.

use super::opcoes::{ModoCompatibilidade, OpcoesRealista, QualidadeRealista};

/// Luzes (as mais intensas) no modo compatível, na navegação.
pub const LUZES_MAXIMAS: u32 = 32;
/// Luzes no modo compatível, na imagem final.
pub const LUZES_MAXIMAS_FINAL: u32 = 128;
/// Raio máximo do GTAO na tela, em pixels, no modo compatível.
pub const TETO_DO_RAIO_AO_PX: u32 = 96;

/// O que a placa deixa fazer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capacidades {
    /// `Rgba16Float` pode ser alvo de desenho (cor HDR e acúmulo).
    pub hdr_renderizavel: bool,
    /// `R16Float` pode ser alvo de desenho (GTAO).
    pub ao_renderizavel: bool,
    /// O dispositivo tem compute e armazenamento suficientes para a luz indireta (ver
    /// [`crate::abertura`]): o que ele **negociou**, não o que o adaptador poderia dar.
    pub compute: bool,
    /// O maior `storage buffer` que um shader pode ligar (`max_storage_buffer_binding_size` do
    /// dispositivo). Zero sem compute.
    pub limite_de_binding: u64,
    /// O maior buffer que o dispositivo cria (`max_buffer_size`).
    pub limite_de_buffer: u64,
    /// Nome do adaptador (para mostrar; não decide nada).
    pub nome: String,
}

/// O dispositivo com estes limites tem o que o compute da luz indireta pede?
pub fn limites_servem_a_indireta(l: &wgpu::Limits) -> bool {
    l.max_storage_buffers_per_shader_stage >= crate::abertura::BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS
        && l.max_storage_buffer_binding_size >= crate::abertura::BINDING_MINIMO_UTIL
        && l.max_compute_invocations_per_workgroup
            >= crate::abertura::LADO_DO_GRUPO * crate::abertura::LADO_DO_GRUPO
        && l.max_compute_workgroup_size_x >= crate::abertura::LADO_DO_GRUPO
        && l.max_compute_workgroup_size_y >= crate::abertura::LADO_DO_GRUPO
        && l.max_compute_workgroup_size_z >= 1
        && l.max_compute_workgroups_per_dimension >= crate::abertura::GRUPOS_POR_DIMENSAO
        && l.max_compute_workgroup_storage_size >= crate::abertura::MEMORIA_DE_GRUPO_NECESSARIA
}

impl Capacidades {
    /// Tudo disponível (o que WebGPU, DX12 e Vulkan garantem).
    pub fn completas() -> Self {
        Capacidades {
            hdr_renderizavel: true,
            ao_renderizavel: true,
            compute: true,
            limite_de_binding: 128 << 20,
            limite_de_buffer: 256 << 20,
            nome: String::new(),
        }
    }

    /// Consulta o adaptador: `get_texture_format_features(f).allowed_usages` tem
    /// `RENDER_ATTACHMENT`?
    ///
    /// `compute` e os limites vêm do **adaptador**: use [`com_limites_do`](Self::com_limites_do) com o
    /// dispositivo aberto para o que foi de fato negociado.
    pub fn do_adaptador(adaptador: &wgpu::Adapter) -> Self {
        let renderizavel = |f| {
            adaptador
                .get_texture_format_features(f)
                .allowed_usages
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        };
        Capacidades {
            hdr_renderizavel: renderizavel(wgpu::TextureFormat::Rgba16Float),
            ao_renderizavel: renderizavel(wgpu::TextureFormat::R16Float),
            compute: adaptador
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
                && limites_servem_a_indireta(&adaptador.limits()),
            limite_de_binding: adaptador.limits().max_storage_buffer_binding_size,
            limite_de_buffer: adaptador.limits().max_buffer_size,
            nome: adaptador.get_info().name,
        }
    }

    /// Troca o que vale para a luz indireta pelos limites do **dispositivo** (o negociado na
    /// abertura: com a abertura automática do Slint, sem compute e sem armazenamento).
    pub fn com_limites_do(mut self, dispositivo: &wgpu::Device) -> Self {
        let l = dispositivo.limits();
        self.compute = self.compute && limites_servem_a_indireta(&l);
        self.limite_de_binding = l.max_storage_buffer_binding_size;
        self.limite_de_buffer = l.max_buffer_size;
        self
    }

    /// Só com o dispositivo: cria uma textura de 1 x 1 de cada formato sob um escopo de erro de
    /// validação. Vale onde o escopo resolve na hora (nativo); onde não resolve (navegador), assume
    /// que dá e o programa deve usar [`do_adaptador`](Self::do_adaptador).
    pub fn do_dispositivo(dispositivo: &wgpu::Device) -> Self {
        let renderizavel = |f: wgpu::TextureFormat| {
            let escopo = dispositivo.push_error_scope(wgpu::ErrorFilter::Validation);
            let _t = dispositivo.create_texture(&wgpu::TextureDescriptor {
                label: Some("sonda de formato"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: f,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let erro = crate::gpu::resolvido_na_hora(escopo.pop());
            !matches!(erro, Some(Some(_)))
        };
        Capacidades {
            hdr_renderizavel: renderizavel(wgpu::TextureFormat::Rgba16Float),
            ao_renderizavel: renderizavel(wgpu::TextureFormat::R16Float),
            compute: true,
            limite_de_binding: 0,
            limite_de_buffer: 0,
            nome: dispositivo.adapter_info().name,
        }
        .com_limites_do(dispositivo)
    }

    /// Falta alguma coisa que o modo normal precisa.
    pub fn incompleta(&self) -> bool {
        !(self.hdr_renderizavel && self.ao_renderizavel)
    }
}

impl Default for Capacidades {
    fn default() -> Self {
        Self::completas()
    }
}

/// Como o quadro será desenhado, depois de juntar a escolha do usuário com o que a placa faz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolvido {
    /// O modo compatível está valendo.
    pub compativel: bool,
    /// Os alvos de cor são de 8 bits (sem `Rgba16Float` renderizável).
    pub alvos_de_8_bits: bool,
    /// O GTAO usa `R8Unorm` (sem `R16Float` renderizável).
    pub ao_de_8_bits: bool,
}

/// Junta a escolha e as capacidades. Sem float renderizável o modo compatível é **forçado** (não
/// há como desenhar o modo normal), mesmo que o usuário peça `Normal`.
pub fn resolver(modo: ModoCompatibilidade, caps: &Capacidades) -> Resolvido {
    let compativel = match modo {
        ModoCompatibilidade::Compativel => true,
        ModoCompatibilidade::Normal => caps.incompleta(),
        ModoCompatibilidade::Automatico => caps.incompleta(),
    };
    Resolvido {
        compativel,
        alvos_de_8_bits: !caps.hdr_renderizavel,
        ao_de_8_bits: !caps.ao_renderizavel,
    }
}

/// As opções com os limites do modo compatível (ver o módulo). Fora do modo, devolve as mesmas.
pub fn efetivas(opcoes: &OpcoesRealista, r: &Resolvido) -> OpcoesRealista {
    let mut o = opcoes.clone();
    if !r.compativel {
        return o;
    }
    let final_ = opcoes.qualidade.imagem_final;
    let q = &mut o.qualidade;
    *q = QualidadeRealista {
        cascatas: 1,
        tamanho_sombra: q.tamanho_sombra.min(1024),
        raio_pcf: q.raio_pcf.min(if final_ { 1 } else { 0 }),
        // Sem alvo de ponto flutuante não há como somar os quadros do acúmulo.
        amostras_antisserrilhado: if r.alvos_de_8_bits {
            1
        } else {
            q.amostras_antisserrilhado
        },
        fxaa: q.fxaa || r.alvos_de_8_bits,
        resolucao_ceu: q.resolucao_ceu.min(if final_ { 64 } else { 16 }),
        lado_textura: q.lado_textura.min(if final_ { 1024 } else { 512 }),
        orcamento_texturas_mib: q.orcamento_texturas_mib.min(if final_ { 192 } else { 64 }),
        sombras_spot: 0,
        espelhos_planares: 0,
        luzes_maximas: q.luzes_maximas.min(if final_ {
            LUZES_MAXIMAS_FINAL
        } else {
            LUZES_MAXIMAS
        }),
        teto_raio_ao_px: if q.teto_raio_ao_px == 0 {
            TETO_DO_RAIO_AO_PX
        } else {
            q.teto_raio_ao_px.min(TETO_DO_RAIO_AO_PX)
        },
        ..*q
    };
    if !final_ {
        o.oclusao_ambiente = false;
    }
    o
}

/// As opções que o quadro realmente usa nesta placa: a escolha do usuário (`opcoes.compatibilidade`)
/// junto com o que a placa faz. Quem calcula coisas que dependem do que o render faz (a margem dos
/// blocos da exportação, a estimativa de memória) deve partir destas, não das opções cruas.
pub fn opcoes_efetivas(opcoes: &OpcoesRealista, capacidades: &Capacidades) -> OpcoesRealista {
    efetivas(opcoes, &resolver(opcoes.compatibilidade, capacidades))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A3 da revisão do PR 51: a checagem que protege um dispositivo aberto **fora** de `abertura`
    /// (o do Slint, por exemplo) também exige a memória de grupo da pilha da travessia, e cada limite
    /// que a luz indireta pede é conferido.
    #[test]
    fn os_limites_do_dispositivo_servem_a_indireta_so_com_a_memoria_de_grupo_da_pilha() {
        use crate::abertura::MEMORIA_DE_GRUPO_NECESSARIA;
        let bons = wgpu::Limits {
            max_compute_workgroup_storage_size: MEMORIA_DE_GRUPO_NECESSARIA,
            ..wgpu::Limits::default()
        };
        assert!(limites_servem_a_indireta(&bons));
        // Um byte a menos de memória de grupo: a pilha de 16 KiB não cabe.
        let sem_pilha = wgpu::Limits {
            max_compute_workgroup_storage_size: MEMORIA_DE_GRUPO_NECESSARIA - 1,
            ..bons.clone()
        };
        assert!(!limites_servem_a_indireta(&sem_pilha));
        // Os outros limites também recusam.
        let sem_buffers = wgpu::Limits {
            max_storage_buffers_per_shader_stage: 0,
            ..bons.clone()
        };
        assert!(!limites_servem_a_indireta(&sem_buffers));
        let sem_invocacoes = wgpu::Limits {
            max_compute_invocations_per_workgroup: 1,
            ..bons
        };
        assert!(!limites_servem_a_indireta(&sem_invocacoes));
    }

    #[test]
    fn automatico_so_liga_quando_falta_formato() {
        let boa = Capacidades::completas();
        let sem_hdr = Capacidades {
            hdr_renderizavel: false,
            ..Capacidades::completas()
        };
        let sem_ao = Capacidades {
            ao_renderizavel: false,
            ..Capacidades::completas()
        };
        assert!(!resolver(ModoCompatibilidade::Automatico, &boa).compativel);
        assert!(!resolver(ModoCompatibilidade::Normal, &boa).compativel);
        assert!(resolver(ModoCompatibilidade::Compativel, &boa).compativel);
        let r = resolver(ModoCompatibilidade::Automatico, &sem_hdr);
        assert!(r.compativel && r.alvos_de_8_bits && !r.ao_de_8_bits);
        let r = resolver(ModoCompatibilidade::Automatico, &sem_ao);
        assert!(r.compativel && !r.alvos_de_8_bits && r.ao_de_8_bits);
        // Pedir "normal" onde não dá não adianta: não há como desenhar em float.
        assert!(resolver(ModoCompatibilidade::Normal, &sem_hdr).compativel);
        // O modo forçado numa placa boa não troca os alvos.
        let r = resolver(ModoCompatibilidade::Compativel, &boa);
        assert!(!r.alvos_de_8_bits && !r.ao_de_8_bits);
    }

    #[test]
    fn fora_do_modo_as_opcoes_nao_mudam() {
        let o = OpcoesRealista::default().para_imagem_final();
        let r = resolver(ModoCompatibilidade::Normal, &Capacidades::completas());
        assert_eq!(efetivas(&o, &r).qualidade, o.qualidade);
        assert_eq!(efetivas(&o, &r).oclusao_ambiente, o.oclusao_ambiente);
    }

    #[test]
    fn o_modo_compativel_simplifica_a_navegacao_e_a_imagem_final() {
        let r = resolver(ModoCompatibilidade::Compativel, &Capacidades::completas());
        let nav = efetivas(&OpcoesRealista::default(), &r);
        assert_eq!(nav.qualidade.cascatas, 1);
        assert_eq!(nav.qualidade.raio_pcf, 0);
        assert_eq!(nav.qualidade.espelhos_planares, 0);
        assert_eq!(nav.qualidade.sombras_spot, 0);
        assert!(!nav.oclusao_ambiente);
        assert_eq!(nav.qualidade.luzes_maximas, LUZES_MAXIMAS);
        assert_eq!(nav.qualidade.lado_textura, 512);
        let fin = efetivas(&OpcoesRealista::default().para_imagem_final(), &r);
        assert_eq!(fin.qualidade.cascatas, 1);
        assert_eq!(fin.qualidade.raio_pcf, 1);
        assert!(fin.oclusao_ambiente, "a imagem final mantém o GTAO");
        assert_eq!(fin.qualidade.teto_raio_ao_px, TETO_DO_RAIO_AO_PX);
        assert_eq!(fin.qualidade.amostras_antisserrilhado, 4);
        assert_eq!(fin.qualidade.luzes_maximas, LUZES_MAXIMAS_FINAL);
        // Com alvos de 8 bits, uma amostra e FXAA.
        let r8 = resolver(
            ModoCompatibilidade::Automatico,
            &Capacidades {
                hdr_renderizavel: false,
                ..Capacidades::completas()
            },
        );
        let fin8 = efetivas(&OpcoesRealista::default().para_imagem_final(), &r8);
        assert_eq!(fin8.qualidade.amostras_antisserrilhado, 1);
        assert!(fin8.qualidade.fxaa);
    }

    /// A imagem final é a que o campo diz, não a que parece pelas amostras e pelo FXAA: uma
    /// qualidade de navegação com 1 amostra e sem FXAA segue sendo de navegação (sem GTAO), uma de
    /// imagem final com 1 amostra e FXAA segue sendo final (mantém o GTAO), e aplicar as opções
    /// efetivas duas vezes dá o mesmo que uma (os alvos de 8 bits trocam as amostras e o FXAA).
    #[test]
    fn a_imagem_final_vem_do_campo_e_nao_das_amostras() {
        let r = resolver(ModoCompatibilidade::Compativel, &Capacidades::completas());
        let mut nav = OpcoesRealista::default();
        nav.qualidade.fxaa = false;
        assert_eq!(nav.qualidade.amostras_antisserrilhado, 1);
        assert!(!efetivas(&nav, &r).oclusao_ambiente, "navegação sem GTAO");
        assert_eq!(efetivas(&nav, &r).qualidade.lado_textura, 512);
        let mut fin = OpcoesRealista::default().para_imagem_final();
        fin.qualidade.amostras_antisserrilhado = 1;
        fin.qualidade.fxaa = true;
        assert!(efetivas(&fin, &r).oclusao_ambiente, "final mantém o GTAO");
        assert_eq!(efetivas(&fin, &r).qualidade.lado_textura, 1024);
        // Idempotente, inclusive nos alvos de 8 bits.
        let r8 = resolver(
            ModoCompatibilidade::Automatico,
            &Capacidades {
                hdr_renderizavel: false,
                ..Capacidades::completas()
            },
        );
        let uma = efetivas(&OpcoesRealista::default().para_imagem_final(), &r8);
        assert_eq!(efetivas(&uma, &r8).qualidade, uma.qualidade);
        assert_eq!(efetivas(&uma, &r8).oclusao_ambiente, uma.oclusao_ambiente);
    }
}
