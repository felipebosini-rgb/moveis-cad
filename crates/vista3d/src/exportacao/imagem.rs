//! A exportação em si: desenha a imagem final (em blocos, se preciso), junta os pedaços na CPU e
//! gera os passes para a IA.
//!
//! ```ignore
//! let pedido = PedidoExportacao::nova(3840, 2160, &opcoes);
//! let exportada = renderizador.exportar_imagem(&camera, &pedido, None)?;
//! let png = exportada.png_da_cor(&textos)?;
//! ```
//!
//! O `vista3d` não grava arquivos: devolve os bytes (PNG e JSON) e quem chama grava.

use super::ErroExportacao;
use super::blocos::{Bloco, margem_necessaria, planejar_blocos, validar_tamanho};
use super::json::analisar;
use super::medidas::{EntradaMedidas, gerar_medidas};
use super::passes::{
    ALBEDO_VAZIO, NORMAL_VAZIA, RegrasDeClasse, classes_por_id, contornos, imagem_de_grupos,
    mascara,
};
use super::png::{FormatoPng, codificar_png, textos_padrao};
use crate::camera::CameraVista;
use crate::gpu::{ModoVista, OpcoesDesenho, Renderizador};
use crate::realista::janela::JanelaImagem;
use crate::realista::opcoes::OpcoesRealista;

/// Pedido de [`Renderizador::exportar_imagem`].
#[derive(Clone, Debug)]
pub struct PedidoExportacao<'a> {
    pub largura: u32,
    pub altura: u32,
    /// As opções do Realista da imagem (para a imagem final, use
    /// [`OpcoesRealista::para_imagem_final`]).
    pub opcoes: &'a OpcoesRealista,
    /// Gera também os passes para a IA (albedo, profundidade, normais, ids, grupos, máscara,
    /// contornos) e o JSON de medidas.
    pub passes: bool,
    /// A regra travado/livre dos passes.
    pub regras: RegrasDeClasse,
    /// Grupos que vêm primeiro (e nesta ordem) em `-grupos.png`.
    pub ordem_dos_grupos: Vec<String>,
    /// Maior lado de textura que a exportação pode usar. `None` = o do dispositivo. Um valor
    /// menor força os blocos (testes; placas com pouca memória); um maior que o do dispositivo é
    /// ignorado.
    pub limite_de_textura: Option<u32>,
    /// Margem dos blocos em pixels no lugar da calculada por
    /// [`margem_necessaria`](super::blocos::margem_necessaria) (testes: com 0 as emendas
    /// aparecem; não use no programa).
    pub margem_forcada: Option<u32>,
}

impl<'a> PedidoExportacao<'a> {
    pub fn nova(largura: u32, altura: u32, opcoes: &'a OpcoesRealista) -> Self {
        PedidoExportacao {
            largura,
            altura,
            opcoes,
            passes: false,
            regras: RegrasDeClasse::default(),
            ordem_dos_grupos: Vec::new(),
            limite_de_textura: None,
            margem_forcada: None,
        }
    }

    pub fn com_passes(mut self) -> Self {
        self.passes = true;
        self
    }
}

/// Os passes para a IA de uma imagem inteira (ver [`super::passes`] para os formatos).
#[derive(Clone, Debug, PartialEq)]
pub struct PassesIa {
    pub largura: u32,
    pub altura: u32,
    /// RGB de 8 bits (sRGB).
    pub albedo: Vec<u8>,
    /// Distância ao plano da câmera, em mm (0 = vazio).
    pub profundidade: Vec<u16>,
    /// RGB de 8 bits.
    pub normais: Vec<u8>,
    /// O id do objeto de cada pixel (0 = vazio).
    pub ids: Vec<u32>,
    /// A aparência (material) de cada pixel, para os contornos.
    pub materiais: Vec<u16>,
    pub mascara: Vec<u8>,
    /// O cinza do grupo de cada pixel (`indice * passo`): cabe em 8 bits, ou em 16 bits se
    /// `grupos_em_16_bits` (mais de 255 grupos).
    pub grupos: Vec<u16>,
    pub grupos_em_16_bits: bool,
    pub contornos: Vec<u8>,
    /// O JSON de medidas.
    pub medidas: String,
}

/// Um arquivo pronto para gravar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivoExportado {
    pub nome: String,
    pub bytes: Vec<u8>,
}

/// Os sufixos dos arquivos dos passes, depois do nome base (sem extensão da imagem): os oito
/// arquivos que [`PassesIa::arquivos`] devolve, nesta ordem. Quem grava usa a lista para achar
/// passes antigos com o mesmo nome base.
pub const SUFIXOS_DOS_PASSES: [&str; 8] = [
    "-albedo.png",
    "-profundidade.png",
    "-normais.png",
    "-ids.png",
    "-grupos.png",
    "-mascara.png",
    "-contornos.png",
    "-medidas.json",
];

impl PassesIa {
    /// Os arquivos dos passes, com o `nome_base` sem extensão: `-albedo.png`, `-profundidade.png`,
    /// `-normais.png`, `-ids.png`, `-grupos.png`, `-mascara.png`, `-contornos.png` e
    /// `-medidas.json` ([`SUFIXOS_DOS_PASSES`]). Os PNG levam `textos` além do padrão.
    ///
    /// O `nome` de cada [`ArquivoExportado`] é `nome_base` + sufixo. Quem tem um nome que não é
    /// UTF-8 (um caminho do sistema) passa `""` como `nome_base` e junta o sufixo ao caminho dele
    /// como `OsString`, sem passar por texto.
    pub fn arquivos(
        &self,
        nome_base: &str,
        textos: &[(String, String)],
    ) -> Result<Vec<ArquivoExportado>, ErroExportacao> {
        let (l, a) = (self.largura, self.altura);
        let mut t = textos_padrao();
        t.extend_from_slice(textos);
        let ids_rgb: Vec<u8> = self
            .ids
            .iter()
            .flat_map(|&id| super::passes::codificar_id(id))
            .collect();
        let conteudos = [
            codificar_png(l, a, &self.albedo, FormatoPng::Rgb8Srgb, &t)?,
            codificar_png(
                l,
                a,
                bytemuck::cast_slice(&self.profundidade),
                FormatoPng::Cinza16,
                &t,
            )?,
            codificar_png(l, a, &self.normais, FormatoPng::Rgb8Dados, &t)?,
            codificar_png(l, a, &ids_rgb, FormatoPng::Rgb8Dados, &t)?,
            if self.grupos_em_16_bits {
                codificar_png(
                    l,
                    a,
                    bytemuck::cast_slice(&self.grupos),
                    FormatoPng::Cinza16,
                    &t,
                )?
            } else {
                let oito: Vec<u8> = self.grupos.iter().map(|&g| g as u8).collect();
                codificar_png(l, a, &oito, FormatoPng::Cinza8, &t)?
            },
            codificar_png(l, a, &self.mascara, FormatoPng::Cinza8, &t)?,
            codificar_png(l, a, &self.contornos, FormatoPng::Cinza8, &t)?,
            self.medidas.clone().into_bytes(),
        ];
        Ok(SUFIXOS_DOS_PASSES
            .iter()
            .zip(conteudos)
            .map(|(sufixo, bytes)| ArquivoExportado {
                nome: format!("{nome_base}{sufixo}"),
                bytes,
            })
            .collect())
    }
}

/// O resultado de uma exportação.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagemExportada {
    pub largura: u32,
    pub altura: u32,
    /// RGB de 8 bits (sRGB), linha por linha, de cima para baixo.
    pub cor: Vec<u8>,
    pub passes: Option<PassesIa>,
    /// Quantos blocos foram desenhados (1 = a imagem coube inteira).
    pub blocos: usize,
    /// A margem (px) de cada bloco que tem vizinho.
    pub margem: u32,
}

impl ImagemExportada {
    /// O PNG da imagem final (8 bits sRGB), com o texto padrão (programa e versão) mais `textos`.
    pub fn png_da_cor(&self, textos: &[(String, String)]) -> Result<Vec<u8>, ErroExportacao> {
        let mut t = textos_padrao();
        t.extend_from_slice(textos);
        codificar_png(
            self.largura,
            self.altura,
            &self.cor,
            FormatoPng::Rgb8Srgb,
            &t,
        )
    }
}

impl Renderizador {
    /// Exporta a cena como imagem final `largura × altura` (até 3840 no maior lado), com os passes
    /// para a IA se o pedido os quer. A câmera dá a **proporção** (a imagem tem a do pedido; use o
    /// mesmo `largura / altura` da vista para o mesmo enquadramento).
    ///
    /// Quando a imagem passa do limite de textura do dispositivo, ela é desenhada em **blocos** com
    /// margem para os efeitos de tela (ver [`super::blocos`]); cada pixel sai igual ao da imagem
    /// inteira, a menos de arredondamentos de `f32` em bordas de triângulos.
    ///
    /// `progresso(feitos, total)` é chamado antes de cada bloco, **de novo** depois de a cor do
    /// bloco ser lida (antes dos passes), a cada faixa de linhas dos passes e ao fim; devolver
    /// `false` em **qualquer** desses pontos cancela (erro [`ErroExportacao::Cancelada`]; nada é
    /// devolvido). Vale também para a imagem de um bloco só. Um desenho já enviado à GPU não é
    /// interrompido: o cancelamento vale a partir do ponto seguinte. O desenho bloqueia a thread
    /// que chama: o app deve chamá-lo fora da thread da interface.
    pub fn exportar_imagem(
        &mut self,
        camera: &CameraVista,
        pedido: &PedidoExportacao<'_>,
        progresso: Option<&mut dyn FnMut(usize, usize) -> bool>,
    ) -> Result<ImagemExportada, ErroExportacao> {
        // Uma cena que não coube nos buffers da placa tem objetos fora do desenho: a imagem (e o
        // JSON de medidas) ficariam incompletos, então a exportação recusa em vez de entregar um
        // arquivo infiel.
        if let Some(excesso) = self.malha_acima_do_limite() {
            return Err(ErroExportacao::CenaAcimaDoLimite(excesso.clone()));
        }
        // Erros do wgpu (falta de memória, validação) viram `Err`, não pânico; e, com sucesso ou
        // não, os alvos dos passes não ficam retidos.
        // A exportação usa sempre a malha completa (o render é fiel ao modelo): os níveis de
        // detalhe da navegação ficam de fora.
        self.definir_exportando(true);
        let (resultado, erro_de_gpu) =
            self.capturar_erros_de_gpu(|r| r.exportar_sem_escopo(camera, pedido, progresso));
        self.definir_exportando(false);
        self.soltar_alvos_dos_passes();
        match erro_de_gpu {
            Some((true, texto)) => Err(ErroExportacao::MemoriaInsuficiente(texto)),
            Some((false, texto)) => Err(ErroExportacao::ErroDaPlaca(texto)),
            None => resultado,
        }
    }

    fn exportar_sem_escopo(
        &mut self,
        camera: &CameraVista,
        pedido: &PedidoExportacao<'_>,
        mut progresso: Option<&mut dyn FnMut(usize, usize) -> bool>,
    ) -> Result<ImagemExportada, ErroExportacao> {
        let (largura, altura) = validar_tamanho(pedido.largura, pedido.altura)?;
        let limite_do_dispositivo = self.limite_de_textura();
        let limite = pedido
            .limite_de_textura
            .map_or(limite_do_dispositivo, |l| l.min(limite_do_dispositivo));
        // A margem depende do que o render faz de fato: no modo de compatibilidade o teto do raio
        // do GTAO é em pixels fixos, e o FXAA é obrigatório sem alvo de ponto flutuante.
        let efetivas = self.opcoes_efetivas(pedido.opcoes);
        let qualidade = efetivas.qualidade.validada(limite);
        let margem = pedido
            .margem_forcada
            .unwrap_or_else(|| margem_necessaria(&qualidade, efetivas.oclusao_ambiente, altura));
        let blocos = planejar_blocos(largura, altura, limite, margem)?;
        let total = blocos.len();
        let n_pixels = largura as usize * altura as usize;
        let mut cor = vec![0u8; n_pixels * 3];
        let mut brutos = pedido.passes.then(|| BrutosDosPasses::novos(n_pixels));

        for (i, bloco) in blocos.iter().enumerate() {
            continuar(&mut progresso, i, total)?;
            self.desenhar_bloco(
                camera,
                pedido,
                bloco,
                (i, total),
                largura,
                altura,
                &mut cor,
                brutos.as_mut(),
                &mut progresso,
            )?;
        }
        continuar(&mut progresso, total, total)?;

        let passes = match (brutos, self.cena_atual()) {
            (Some(b), Some(cena)) => Some(b.concluir(
                largura,
                altura,
                &cena,
                camera,
                &pedido.regras,
                &pedido.ordem_dos_grupos,
            )),
            (Some(b), None) => Some(b.concluir(
                largura,
                altura,
                &crate::cena::CenaVista::vazia(),
                camera,
                &pedido.regras,
                &pedido.ordem_dos_grupos,
            )),
            (None, _) => None,
        };
        Ok(ImagemExportada {
            largura,
            altura,
            cor,
            passes,
            blocos: total,
            margem,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn desenhar_bloco(
        &mut self,
        camera: &CameraVista,
        pedido: &PedidoExportacao<'_>,
        bloco: &Bloco,
        (indice, total): (usize, usize),
        largura: u32,
        altura: u32,
        cor: &mut [u8],
        brutos: Option<&mut BrutosDosPasses>,
        progresso: &mut Option<&mut dyn FnMut(usize, usize) -> bool>,
    ) -> Result<(), ErroExportacao> {
        let inteira = total == 1;
        let janela = (!inteira).then_some(JanelaImagem {
            x: bloco.alvo.x,
            y: bloco.alvo.y,
            largura_total: largura,
            altura_total: altura,
        });
        self.desenhar_em_janela(
            camera,
            &OpcoesDesenho {
                modo: ModoVista::Realista,
                realista: Some(pedido.opcoes),
                ..OpcoesDesenho::default()
            },
            bloco.alvo.largura,
            bloco.alvo.altura,
            janela,
        );
        // O conteúdo dentro do alvo.
        let regiao = (
            bloco.conteudo.x - bloco.alvo.x,
            bloco.conteudo.y - bloco.alvo.y,
            bloco.conteudo.largura,
            bloco.conteudo.altura,
        );
        let rgba = self
            .ler_cor_da_regiao(regiao)
            .map_err(ErroExportacao::Gpu)?;
        copiar_para_rgb(&rgba, 4, &bloco.conteudo, largura, cor);
        // A pessoa pode ter apertado "Parar" enquanto a GPU desenhava a cor.
        continuar(progresso, indice, total)?;
        if let Some(b) = brutos {
            let conteudo = bloco.conteudo;
            let mut cancelada = false;
            // Imagem de um bloco só: os alvos de tela (285 MiB a 4K) não servem mais aos passes e
            // saem da memória antes de os alvos dos passes (158 MiB) existirem. Em blocos o
            // próximo bloco precisa deles.
            if inteira {
                self.soltar_alvos_de_tela();
            }
            let tamanho = (bloco.alvo.largura, bloco.alvo.altura);
            self.desenhar_passes_do_ultimo_quadro(
                camera,
                pedido.opcoes,
                regiao,
                tamanho,
                &mut |y, p| {
                    // A faixa é um retângulo de largura inteira do conteúdo, `p.altura` linhas.
                    let r = super::blocos::Retangulo {
                        x: conteudo.x,
                        y: conteudo.y + y,
                        largura: conteudo.largura,
                        altura: p.altura,
                    };
                    b.guardar(&p, &r, largura);
                    cancelada = continuar(progresso, indice, total).is_err();
                    !cancelada
                },
            )
            .map_err(ErroExportacao::Gpu)?;
            if cancelada {
                return Err(ErroExportacao::Cancelada);
            }
        }
        Ok(())
    }
}

/// Chama o progresso (se há) e devolve `Cancelada` se ele pediu para parar.
fn continuar(
    progresso: &mut Option<&mut dyn FnMut(usize, usize) -> bool>,
    feitos: usize,
    total: usize,
) -> Result<(), ErroExportacao> {
    if let Some(p) = progresso.as_mut()
        && !p(feitos, total)
    {
        return Err(ErroExportacao::Cancelada);
    }
    Ok(())
}

/// Copia `rgba` (ou RGB; `bytes_por_pixel`) do retângulo `r` para a imagem `rgb` de largura
/// `largura` (3 bytes por pixel).
fn copiar_para_rgb(
    fonte: &[u8],
    bytes_por_pixel: usize,
    r: &super::blocos::Retangulo,
    largura: u32,
    rgb: &mut [u8],
) {
    for y in 0..r.altura as usize {
        for x in 0..r.largura as usize {
            let i = (y * r.largura as usize + x) * bytes_por_pixel;
            let o = ((r.y as usize + y) * largura as usize + r.x as usize + x) * 3;
            rgb[o..o + 3].copy_from_slice(&fonte[i..i + 3]);
        }
    }
}

/// Os passes crus, montados bloco a bloco.
struct BrutosDosPasses {
    albedo: Vec<u8>,
    profundidade: Vec<u16>,
    normais: Vec<u8>,
    ids: Vec<u32>,
    materiais: Vec<u16>,
}

impl BrutosDosPasses {
    fn novos(n_pixels: usize) -> Self {
        BrutosDosPasses {
            albedo: vec![0; n_pixels * 3],
            profundidade: vec![0; n_pixels],
            normais: vec![0; n_pixels * 3],
            ids: vec![0; n_pixels],
            materiais: vec![0; n_pixels],
        }
    }

    fn guardar(
        &mut self,
        p: &crate::realista::render::PassesBrutosDoBloco,
        r: &super::blocos::Retangulo,
        largura: u32,
    ) {
        copiar_para_rgb(&p.albedo, 4, r, largura, &mut self.albedo);
        copiar_para_rgb(&p.normal, 4, r, largura, &mut self.normais);
        for y in 0..r.altura as usize {
            for x in 0..r.largura as usize {
                let i = (y * r.largura as usize + x) * 4;
                let o = (r.y as usize + y) * largura as usize + r.x as usize + x;
                self.ids[o] =
                    u32::from(p.id[i]) | u32::from(p.id[i + 1]) << 8 | u32::from(p.id[i + 2]) << 16;
                self.profundidade[o] = u16::from(p.extra[i]) << 8 | u16::from(p.extra[i + 1]);
                self.materiais[o] = u16::from(p.extra[i + 2]) << 8 | u16::from(p.extra[i + 3]);
            }
        }
    }

    /// Fecha os passes: os pixels sem objeto ganham os valores de "vazio" e saem a máscara, os
    /// grupos, os contornos e o JSON.
    fn concluir(
        mut self,
        largura: u32,
        altura: u32,
        cena: &crate::cena::CenaVista,
        camera: &CameraVista,
        regras: &RegrasDeClasse,
        ordem: &[String],
    ) -> PassesIa {
        for (i, &id) in self.ids.iter().enumerate() {
            if id == 0 {
                self.albedo[i * 3..i * 3 + 3].copy_from_slice(&ALBEDO_VAZIO);
                self.normais[i * 3..i * 3 + 3].copy_from_slice(&NORMAL_VAZIA);
                self.profundidade[i] = 0;
                self.materiais[i] = 0;
            }
        }
        let classes = classes_por_id(cena, regras);
        let medidas = gerar_medidas(&EntradaMedidas {
            cena,
            camera,
            largura,
            altura,
            ids: &self.ids,
            regras,
            ordem_dos_grupos: ordem,
        });
        debug_assert!(analisar(&medidas.texto).is_ok());
        let mascara = mascara(&self.ids, &classes);
        let grupos = imagem_de_grupos(
            &self.ids,
            &medidas.grupo_do_id,
            medidas.passo_dos_grupos,
            medidas.grupos_em_16_bits,
        );
        let contornos = contornos(&self.ids, &self.materiais, largura, altura);
        PassesIa {
            largura,
            altura,
            albedo: self.albedo,
            profundidade: self.profundidade,
            normais: self.normais,
            ids: self.ids,
            materiais: self.materiais,
            mascara,
            grupos,
            grupos_em_16_bits: medidas.grupos_em_16_bits,
            contornos,
            medidas: medidas.texto,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn passes_de_2x2() -> PassesIa {
        PassesIa {
            largura: 2,
            altura: 2,
            albedo: vec![255; 12],
            profundidade: vec![0; 4],
            normais: vec![128; 12],
            ids: vec![0; 4],
            materiais: vec![0; 4],
            mascara: vec![0; 4],
            grupos: vec![0; 4],
            grupos_em_16_bits: false,
            contornos: vec![0; 4],
            medidas: "{}".to_string(),
        }
    }

    #[test]
    fn os_nomes_dos_arquivos_sao_o_nome_base_mais_o_sufixo() {
        let p = passes_de_2x2();
        let com_base = p.arquivos("cozinha", &[]).unwrap();
        let nomes: Vec<_> = com_base.iter().map(|a| a.nome.clone()).collect();
        let esperados: Vec<_> = SUFIXOS_DOS_PASSES
            .iter()
            .map(|s| format!("cozinha{s}"))
            .collect();
        assert_eq!(nomes, esperados);
        // Sem nome base (o app junta o sufixo ao caminho como OsString): só os sufixos.
        let sem_base = p.arquivos("", &[]).unwrap();
        assert!(
            sem_base
                .iter()
                .map(|a| a.nome.as_str())
                .eq(SUFIXOS_DOS_PASSES)
        );
        // Os PNG começam com a assinatura e o JSON é o texto.
        assert_eq!(&sem_base[0].bytes[1..4], b"PNG");
        assert_eq!(sem_base[7].bytes, b"{}");
    }
}
