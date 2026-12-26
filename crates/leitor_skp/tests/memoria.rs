//! Medida de memória por etapa da leitura de um .skp. Só mede: não muda o programa.
//!
//! O que sai, para cada etapa: quanto está vivo no fim dela (`vivos`), o pico dentro dela (`pico na
//! etapa`), a memória residente do processo (Linux: VmRSS e VmHWM; Windows: Get-Process, com a reservada
//! e o pico da reservada; em outros sistemas, `-`) e o tempo desde o começo, sem o tempo de ler a residente.
//! As etapas, nesta ordem: arquivo na memória, fim da varredura, início da montagem, fim da montagem,
//! OpenSKP terminou, conversão, medição das chapas e resultado entregue.
//!
//! Também confere a impressão da cena (um hash por parte que o importador entrega), as contagens do
//! relatório (sem os tempos) e um hash por aviso. Nunca sai texto de aviso, nome, caminho ou camada.
//!
//! Depois de terminar a leitura, o filho imprime `pilha <rótulo>: X KB de 65536 KB (até o fim da OpenSKP)`: o
//! Rss do mapeamento da pilha da thread de leitura, no Linux. Se esse mapeamento passar de 72 MiB (o Linux
//! pode juntar mapeamentos vizinhos) ou fora do Linux, a linha diz `não medido`. Não entra na tabela.
//!
//! O filho também imprime `texturas <rótulo>: N na cena, D descartadas (A acima do limite, B não achadas, C não
//! decodificam)` e `triângulos <rótulo>: F guardados de frente, V de verso, E no modelo aberto com cópias e
//! verso`. Um arquivo real que não entra reprova o teste no fim, depois de gravar o relatório.
//!
//! Como rodar:
//! - `cargo test -p leitor_skp --locked --test memoria`: roda sempre, com .skp sintéticos.
//! - `cargo test --release -p leitor_skp --locked --test memoria -- --ignored --nocapture impressoes_do_corpus`:
//!   impressões do corpus público e dos gerados, sem medir memória. Com `LEITOR_SKP_RELATORIO`, grava.
//! - `cargo test --release -p leitor_skp --locked --test memoria -- --ignored --nocapture memoria_do_gerado_grande`:
//!   gera o gerado grande (400 definições x 1000 faces) e mede a leitura dele num processo filho.
//! - Arquivos reais (sem `LEITOR_SKP_REAIS` o teste escreve NÃO RODOU e passa):
//!   `LEITOR_SKP_REAIS=<pasta> LEITOR_SKP_RELATORIO=<arquivo.md> cargo test --release -p leitor_skp --locked --test memoria -- --ignored --nocapture memoria_dos_arquivos_reais`
//!
//! Cada arquivo real e o gerado grande rodam em processo filho, porque o pico residente de um processo só
//! cresce. Se um filho morre (sem memória, por exemplo), o pai escreve `real-N: o processo caiu (sem memória?)`,
//! segue para o próximo e reprova no fim.

#[path = "comum/memoria.rs"]
mod memoria;

mod comum;

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use comum::listar_skp;
use comum::medicao::{categoria, gravar};
use leitor_skp::interno_para_testes::{
    Etapa, Ganchos, Marco, leitor_com_marcos, ler_como_cena_com_ganchos,
};
use leitor_skp::{Erro, LeituraCena, Opcoes};
use memoria::{Medida, Medidor, tabela};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{VffCreateOptions, VffTextureOptions, create_vff};

/// Ordem das etapas da leitura de um .skp VFF.
const ETAPAS: [&str; 8] = [
    "arquivo na memória",
    "fim da varredura",
    "início da montagem",
    "fim da montagem",
    "OpenSKP terminou",
    "conversão",
    "medição das chapas",
    "resultado entregue",
];

/// O alocador e o pico são do processo inteiro: uma medida por vez neste binário.
static TRAVA: Mutex<()> = Mutex::new(());

/// A pilha medida quando a leitura terminou (`Marco::Terminou`). `None`: a marca não chegou; `Some(None)`:
/// não medida (fora do Linux, ou o mapeamento da pilha passou de 72 MiB).
static PILHA_AO_TERMINAR: Mutex<Option<Option<usize>>> = Mutex::new(None);

/// Mapeamento da pilha maior que isto não é a pilha: o Linux pode juntar mapeamentos vizinhos.
const LIMITE_DO_MAPEAMENTO_DA_PILHA: usize = 72 * 1024 * 1024;

/// Memória residente (Rss, em bytes) do mapeamento que contém a pilha da thread que chama: uma variável
/// local dá o endereço, e `/proc/self/smaps` diz quantas páginas desse mapeamento estão na memória. As
/// páginas tocadas ficam residentes, então o valor é o máximo usado até ali. Fora do Linux, `None`.
fn pilha_usada() -> Option<usize> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let marcador = 0u8;
    let endereco = std::hint::black_box(&marcador) as *const u8 as usize;
    let texto = std::fs::read_to_string("/proc/self/smaps").ok()?;
    let mut no_mapa = false;
    let mut tamanho = None;
    for linha in texto.lines() {
        if let Some((inicio, fim)) = intervalo_do_mapa(linha) {
            no_mapa = inicio <= endereco && endereco < fim;
            tamanho = None;
        } else if !no_mapa {
            continue;
        } else if let Some(resto) = linha.strip_prefix("Size:") {
            tamanho = Some(bytes_do_smaps(resto)?);
        } else if let Some(resto) = linha.strip_prefix("Rss:") {
            let rss = bytes_do_smaps(resto)?;
            // O `Size:` vem antes do `Rss:` no mesmo mapeamento.
            let tamanho_do_mapa = tamanho?;
            return (tamanho_do_mapa <= LIMITE_DO_MAPEAMENTO_DA_PILHA).then_some(rss);
        }
    }
    None
}

/// Um valor `<kB> kB` do `smaps`, depois do nome do campo, em bytes.
fn bytes_do_smaps(resto: &str) -> Option<usize> {
    let kb: usize = resto.split_whitespace().next()?.parse().ok()?;
    Some(kb * 1024)
}

/// O intervalo de endereços de uma linha de cabeçalho de mapeamento do `smaps` (`inicio-fim permissões...`).
fn intervalo_do_mapa(linha: &str) -> Option<(usize, usize)> {
    let primeiro = linha.split_whitespace().next()?;
    let (inicio, fim) = primeiro.split_once('-')?;
    Some((
        usize::from_str_radix(inicio, 16).ok()?,
        usize::from_str_radix(fim, 16).ok()?,
    ))
}

fn escrever_stderr(texto: &str) {
    std::io::stderr()
        .write_all(texto.as_bytes())
        .expect("escrever no stderr");
}

fn nome_do_marco(marco: Marco) -> &'static str {
    match marco {
        Marco::FimDaVarredura => "fim da varredura",
        Marco::InicioDaMontagem => "início da montagem",
        Marco::FimDaMontagem => "fim da montagem",
        Marco::Terminou => "OpenSKP terminou",
    }
}

fn nome_da_etapa(etapa: Etapa) -> &'static str {
    match etapa {
        Etapa::Conversao => "conversão",
        Etapa::Glb => "GLB montado",
        Etapa::Importador => "medição das chapas",
    }
}

/// Espera os ganchos da leitura soltarem o medidor (a thread de leitura pode segurá-lo um instante).
fn tirar_medidas(mut medidor: Arc<Medidor>) -> Vec<Medida> {
    let prazo = Instant::now() + Duration::from_secs(10);
    loop {
        match Arc::try_unwrap(medidor) {
            Ok(m) => return m.linhas(),
            Err(de_volta) => {
                assert!(
                    Instant::now() < prazo,
                    "os ganchos da leitura seguraram o medidor além do prazo"
                );
                medidor = de_volta;
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

/// Lê os bytes pelo caminho do produto (conversão direta) com os ganchos de medida. Devolve as medidas
/// e o resultado; quem chama decide o que fazer com o erro. Quem chama segura a `TRAVA`, porque ela
/// não é reentrante.
fn medir_com_resultado(bytes: Vec<u8>) -> (Vec<Medida>, Result<LeituraCena, Erro>) {
    let medidor = Arc::new(Medidor::novo());
    medidor.marcar("arquivo na memória");

    let do_marco = Arc::clone(&medidor);
    let ao_marcar: Arc<dyn Fn(Marco) + Send + Sync> = Arc::new(move |marco: Marco| {
        do_marco.marcar(nome_do_marco(marco));
        // Depois da marca: a leitura da pilha (smaps) cai na etapa seguinte, como a da residente.
        if matches!(marco, Marco::Terminou) {
            *PILHA_AO_TERMINAR.lock().unwrap_or_else(|p| p.into_inner()) = Some(pilha_usada());
        }
    });
    let da_etapa = Arc::clone(&medidor);
    let depois_da_etapa: Arc<dyn Fn(Etapa) + Send + Sync> =
        Arc::new(move |etapa: Etapa| da_etapa.marcar(nome_da_etapa(etapa)));

    let ganchos = Ganchos {
        leitor: Some(leitor_com_marcos(ao_marcar)),
        depois_da_etapa: Some(depois_da_etapa),
    };
    let opcoes = Opcoes {
        tempo_maximo: Duration::MAX,
        ..comum::opcoes_padrao()
    };
    let resultado = ler_como_cena_com_ganchos(bytes, &opcoes, ganchos);
    medidor.marcar("resultado entregue");
    (tirar_medidas(medidor), resultado)
}

/// Como [`medir_com_resultado`], mas com a leitura obrigatória: erro aborta o teste (só a categoria).
fn medir_leitura(bytes: Vec<u8>) -> (Vec<Medida>, LeituraCena) {
    let (medidas, resultado) = medir_com_resultado(bytes);
    match resultado {
        Ok(leitura) => (medidas, leitura),
        Err(erro) => panic!("a leitura do .skp de teste falhou: {}", categoria(&erro)),
    }
}

/// Lê sem medir (para a impressão), pelo caminho do produto.
fn ler_ok(bytes: Vec<u8>) -> LeituraCena {
    leitor_skp::ler_como_cena(bytes, &comum::opcoes_padrao())
        .unwrap_or_else(|erro| panic!("a leitura do .skp de teste falhou: {}", categoria(&erro)))
}

/// Gera um .skp VFF: `definicoes` definições, cada uma com `faces` quadrados de 10 x 10 polegadas
/// (passo 20 em X, 20 faces por fileira, 100 de passo em Y), uma textura PNG num material usado por
/// metade das faces, e 3 instâncias de cada definição na raiz.
fn gerar_vff(definicoes: usize, faces: usize) -> Vec<u8> {
    gerar_vff_com_textura(definicoes, faces, &comum::png_de_madeira())
}

/// Como [`gerar_vff`], com `imagem` como bytes da textura `Madeira` (PNG, ou outro formato de teste).
fn gerar_vff_com_textura(definicoes: usize, faces: usize, imagem: &[u8]) -> Vec<u8> {
    assert!(faces >= 1, "definição com zero face não é gerada");
    // Semente e horas fixas: sem elas o GUID e a hora mudam a cada rodada e o arquivo sai diferente.
    let opcoes = VffCreateOptions {
        guid_seed: Some(1),
        save_time: Some(1_700_000_000),
        definition_time: Some(1_700_000_000),
        ..Default::default()
    };
    let mut b = create_vff(opcoes).expect("criar o gerador de .skp");
    let madeira = b
        .add_texture_material_bytes(
            "Madeira",
            imagem,
            &VffTextureOptions {
                image_name: Some("madeira.png".into()),
                filename: Some("madeira.png".into()),
                ..Default::default()
            },
        )
        .expect("adicionar a textura");
    for d in 0..definicoes {
        let mut definicao = b
            .add_component_definition(&format!("D{d}"), &DefinitionOptions::default())
            .expect("criar a definição");
        for k in 0..faces {
            let x = (k % 20) as f64 * 20.0;
            let y = (k / 20) as f64 * 100.0;
            let quadrado = [
                [x, y, 0.0],
                [x + 10.0, y, 0.0],
                [x + 10.0, y + 10.0, 0.0],
                [x, y + 10.0, 0.0],
            ];
            let material = if k % 2 == 0 { Some(madeira) } else { None };
            definicao
                .add_face(
                    &quadrado,
                    &FaceOptions {
                        material,
                        ..Default::default()
                    },
                )
                .expect("adicionar a face");
        }
        let handle = definicao.close().expect("fechar a definição");
        for j in 0..3 {
            b.add_instance(
                &handle,
                &InstanceOptions {
                    translation: [j as f64 * 1000.0, d as f64 * 1000.0, 0.0],
                    ..Default::default()
                },
            )
            .expect("adicionar a instância");
        }
    }
    b.to_bytes().expect("gerar os bytes do .skp")
}

/// Escreve no hasher o que passa por `fmt::Write` (sem montar a `String` inteira).
struct PassaAoHasher<'a>(&'a mut DefaultHasher);

impl std::fmt::Write for PassaAoHasher<'_> {
    fn write_str(&mut self, texto: &str) -> std::fmt::Result {
        self.0.write(texto.as_bytes());
        Ok(())
    }
}

fn escrever_cena(s: &mut PassaAoHasher, cena: &importador::Cena) {
    let importador::Cena {
        formato,
        nos,
        raizes,
        malhas,
        materiais,
        texturas,
        mm_por_unidade,
        unidade_informada,
        eixo_para_cima,
        avisos: _,
        ocorrencias,
        gerador,
        extras,
        medicao_incompleta,
    } = cena;
    let _ = write!(
        s,
        "formato={formato:?};nos={nos:?};raizes={raizes:?};materiais={materiais:?};mm_por_unidade={mm_por_unidade:?};unidade_informada={unidade_informada:?};eixo_para_cima={eixo_para_cima:?};ocorrencias={ocorrencias:?};gerador={gerador:?};extras={extras:?};medicao_incompleta={medicao_incompleta:?};malhas={};texturas={};",
        malhas.len(),
        texturas.len(),
    );
    for malha in malhas {
        let importador::cena::Malha {
            nome,
            triangulos,
            extras,
        } = malha;
        let _ = write!(
            s,
            "malha={nome:?};extras={extras:?};triangulos={};",
            triangulos.len()
        );
        for t in triangulos {
            let importador::candidatas::Triangulo {
                posicoes,
                uvs,
                uv_para_veio,
                material,
            } = t;
            for posicao in posicoes {
                for c in posicao {
                    s.0.write_u64(c.to_bits());
                }
            }
            match uvs {
                Some(uvs) => {
                    s.0.write_u8(1);
                    for uv in uvs {
                        for c in uv {
                            s.0.write_u64(c.to_bits());
                        }
                    }
                }
                None => s.0.write_u8(0),
            }
            s.0.write_u8(u8::from(*uv_para_veio));
            s.0.write_u64(material.map_or(u64::MAX, |m| m as u64));
        }
    }
    for textura in texturas {
        let importador::cena::Textura {
            nome,
            arquivo,
            bytes,
        } = textura;
        let _ = write!(s, "textura={nome:?}|{arquivo:?};");
        match bytes {
            Some(bytes) => {
                s.0.write_u8(1);
                s.0.write(bytes);
            }
            None => s.0.write_u8(0),
        }
    }
}

/// Impressão da cena que o importador entrega: muda se qualquer parte dela mudar. Os avisos ficam de
/// fora de propósito (o próximo PR muda um deles).
fn impressao(cena: &importador::Cena) -> u64 {
    let mut hasher = DefaultHasher::new();
    escrever_cena(&mut PassaAoHasher(&mut hasher), cena);
    hasher.finish()
}

/// Hash de um texto (o `{:?}` das contagens ou o de um aviso), sem mostrar o texto.
fn hash_texto(texto: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(texto.as_bytes());
    hasher.finish()
}

/// As linhas que a medida imprime para uma leitura: a impressão da cena, as contagens do relatório
/// (sem os três tempos) e um hash por aviso, na ordem. Nunca o texto.
fn linhas_de_impressao(rotulo: &str, leitura: &LeituraCena) -> String {
    let mut s = format!("impressão {rotulo}: {:016x}\n", impressao(&leitura.cena));
    let mut relatorio = leitura.relatorio.clone();
    relatorio.tempo_disco = None;
    relatorio.tempo_leitura = Duration::ZERO;
    relatorio.tempo_conversao = None;
    let _ = writeln!(
        s,
        "contagens {rotulo}: {:016x}",
        hash_texto(&format!("{relatorio:?}"))
    );
    for (k, aviso) in leitura.cena.avisos.iter().enumerate() {
        let _ = writeln!(s, "aviso {rotulo} {k}: {:016x}", hash_texto(aviso));
    }
    s
}

/// Quantas texturas a cena tem descartadas, por causa: (acima do limite, não achadas, não decodificam).
fn contagem_de_texturas(cena: &importador::Cena) -> (u64, u64, u64) {
    cena.ocorrencias.iter().fold(
        (0, 0, 0),
        |(acima, nao_achada, nao_decodifica), o| match o.codigo {
            importador::CodigoDeOcorrencia::TexturaAcimaDoLimite => {
                (acima + o.quantidade, nao_achada, nao_decodifica)
            }
            importador::CodigoDeOcorrencia::TexturaNaoAchada => {
                (acima, nao_achada + o.quantidade, nao_decodifica)
            }
            importador::CodigoDeOcorrencia::TexturaNaoDecodifica => {
                (acima, nao_achada, nao_decodifica + o.quantidade)
            }
            _ => (acima, nao_achada, nao_decodifica),
        },
    )
}

/// Quantos avisos são de material com imagem que não é PNG nem JPEG: a OpenSKP deixa o material sem
/// textura e avisa com `Texture of material '...'`. Conta pelo começo do texto (o nome do material não
/// sai daqui).
fn materiais_sem_textura(avisos: &[String]) -> usize {
    avisos
        .iter()
        .filter(|aviso| aviso.contains("Texture of material '"))
        .count()
}

/// Linha das texturas da leitura: as da cena e as descartadas, com a causa, e os materiais sem textura
/// por formato que a OpenSKP não leva.
fn linha_texturas(rotulo: &str, leitura: &LeituraCena) -> String {
    let (acima, nao_achada, nao_decodifica) = contagem_de_texturas(&leitura.cena);
    let sem_textura = materiais_sem_textura(&leitura.relatorio.avisos);
    let mut linha = format!(
        "texturas {rotulo}: {} na cena, {} descartadas ({acima} acima do limite, {nao_achada} não achadas, {nao_decodifica} não decodificam); {sem_textura} materiais sem textura por formato que a OpenSKP não leva",
        leitura.cena.texturas.len(),
        acima + nao_achada + nao_decodifica
    );
    if leitura.relatorio.avisos_omitidos > 0 {
        let _ = write!(
            linha,
            " (conta mínima: {} avisos não foram guardados)",
            leitura.relatorio.avisos_omitidos
        );
    }
    linha.push('\n');
    linha
}

/// Linha dos triângulos da leitura: de frente, de verso e o total do modelo aberto com cópias e verso.
fn linha_triangulos(rotulo: &str, leitura: &LeituraCena) -> String {
    let r = &leitura.relatorio;
    format!(
        "triângulos {rotulo}: {} guardados de frente, {} de verso, {} no modelo aberto com cópias e verso\n",
        r.triangulos_importador, r.triangulos_verso, r.triangulos_expandidos
    )
}

#[test]
fn etapas_da_leitura_saem_na_ordem() {
    // A geração do .skp também entra na conta do alocador: a trava cobre tudo, para o teste do alocador não ver outro teste alocando.
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    *PILHA_AO_TERMINAR.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let (medidas, _leitura) = medir_leitura(gerar_vff(40, 500));
    if cfg!(target_os = "linux") {
        // Zerada antes da leitura: a marca `Terminou` desta leitura é que a preenche.
        let pilha = *PILHA_AO_TERMINAR.lock().unwrap_or_else(|p| p.into_inner());
        assert!(pilha.is_some(), "a marca Terminou não chegou");
    }
    let nomes: Vec<&str> = medidas.iter().map(|m| m.etapa).collect();
    assert_eq!(nomes, ETAPAS);
    for m in &medidas {
        assert!(
            m.vivos <= m.pico_da_etapa,
            "{}: bytes vivos acima do pico da etapa",
            m.etapa
        );
    }
    // O model.dat descomprimido sai antes da montagem: a montagem começa com menos memória viva.
    assert!(
        medidas[2].vivos < medidas[1].vivos,
        "início da montagem ({}) não ficou abaixo do fim da varredura ({})",
        medidas[2].vivos,
        medidas[1].vivos
    );
    // Sem `zerar_pico` em `marcar`, o pico só cresceria e isto falharia.
    assert!(
        medidas[5].pico_da_etapa < medidas[1].pico_da_etapa,
        "conversão ({}) não ficou abaixo do pico da varredura ({})",
        medidas[5].pico_da_etapa,
        medidas[1].pico_da_etapa
    );
    // Só Linux gnu: depois da leitura, a memória livre do alocador volta ao sistema (`malloc_trim`), então o
    // residente do resultado entregue tem de ficar abaixo da metade do residente da medição das chapas.
    if cfg!(all(target_os = "linux", target_env = "gnu")) {
        let residente = |m: &Medida| m.residente.as_ref().map(|r| r.agora);
        if let (Some(chapas), Some(entregue)) = (residente(&medidas[6]), residente(&medidas[7])) {
            assert!(
                entregue < chapas / 2,
                "resultado entregue ({entregue} bytes de residente) não ficou abaixo da metade da medição das chapas ({chapas} bytes)"
            );
        }
    }
    escrever_stderr(&tabela("gerado 40 x 500", &medidas));
}

#[test]
fn textura_acima_do_limite_sai_contada_como_descartada() {
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    // O gerador só aceita PNG ou JPEG (pela assinatura), e a leitura só confere a assinatura e o tamanho: um
    // PNG truncado passa e não é contado aqui (a decodificação é depois). Por isso a textura passa do limite
    // de 32 MiB por imagem (`MAX_BYTES_POR_IMAGEM`): a leitura a descarta e conta como acima do limite.
    let mut grande = b"\x89PNG\r\n\x1a\n".to_vec();
    grande.resize((32 << 20) + 1, 0);
    let leitura = ler_ok(gerar_vff_com_textura(2, 3, &grande));
    let (acima, nao_achada, nao_decodifica) = contagem_de_texturas(&leitura.cena);
    assert_eq!(
        (acima, nao_achada, nao_decodifica),
        (1, 0, 0),
        "a textura acima do limite deveria sair como 1 acima do limite e nada mais (a cena tem {} texturas)",
        leitura.cena.texturas.len()
    );
}

#[test]
fn aviso_de_formato_nao_levado_e_contado() {
    // Formato copiado do aviso da OpenSKP (`face_groups.rs`); nomes de material inventados.
    let avisos = vec![
        "Texture of material 'Carvalho Teste' (Material Falso) is GIF, which a scene cannot carry (only PNG and JPEG): the material is built without its texture (pass original_textures: true to keep it in its own format)".to_string(),
        "Texture of material 'Nogueira Teste' is BMP, which a scene cannot carry (only PNG and JPEG): the material is built without its texture".to_string(),
        "Aviso de outro tipo, sem relação com textura".to_string(),
    ];
    assert_eq!(materiais_sem_textura(&avisos), 2);
    assert_eq!(materiais_sem_textura(&[]), 0);
}

#[test]
fn pilha_usada_fica_entre_zero_e_64_mib() {
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let pilha = pilha_usada();
    if cfg!(target_os = "linux") {
        let bytes = pilha.expect("no Linux a pilha tem de sair do /proc/self/smaps");
        assert!(
            bytes > 0 && bytes < 64 * 1024 * 1024,
            "pilha de {bytes} bytes fora de (0, 64 MiB)"
        );
    } else {
        assert!(pilha.is_none(), "fora do Linux não há pilha medida");
    }
}

#[test]
fn o_alocador_conta_certo() {
    const MB: usize = 1024 * 1024;
    const MARGEM: i64 = 64 * 1024;
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let base = memoria::vivos();
    let conferir = |etapa: &str, esperado: usize| {
        let diff = memoria::vivos() as i64 - base as i64;
        assert!(
            (diff - esperado as i64).abs() <= MARGEM,
            "{etapa}: a conta deu {diff} bytes, esperado {esperado} (margem {MARGEM})"
        );
    };

    let v = Vec::<u8>::with_capacity(8 * MB);
    std::hint::black_box(&v);
    conferir("with_capacity 8 MB", 8 * MB);
    drop(v);
    conferir("depois de soltar o with_capacity", 0);

    let z = vec![0u8; 8 * MB];
    std::hint::black_box(&z);
    conferir("vec![0; 8 MB] (alloc_zeroed)", 8 * MB);
    drop(z);
    conferir("depois de soltar o zerado", 0);

    let mut r = Vec::<u8>::with_capacity(8 * MB);
    r.reserve_exact(16 * MB);
    std::hint::black_box(&r);
    conferir("reserve_exact até 16 MB (realloc para mais)", 16 * MB);
    r.shrink_to(4 * MB);
    std::hint::black_box(&r);
    conferir("shrink_to 4 MB (realloc para menos)", 4 * MB);
    drop(r);
    conferir("depois de soltar o redimensionado", 0);
}

/// O primeiro triângulo com `uvs`, como (índice da malha, índice do triângulo).
fn indice_do_triangulo_com_uvs(cena: &importador::Cena) -> (usize, usize) {
    for (m, malha) in cena.malhas.iter().enumerate() {
        if let Some(t) = malha.triangulos.iter().position(|t| t.uvs.is_some()) {
            return (m, t);
        }
    }
    panic!("a cena gerada não tem triângulo com uvs: o teste não provaria nada")
}

#[test]
fn impressao_muda_quando_a_cena_muda() {
    type Mutacao = (&'static str, fn(&mut importador::Cena));
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let bytes = gerar_vff(2, 3);
    let base = impressao(&ler_ok(bytes.clone()).cena);
    assert_eq!(
        base,
        impressao(&ler_ok(bytes.clone()).cena),
        "a mesma leitura deu impressões diferentes"
    );
    // Cada mutação roda sobre uma leitura nova do mesmo arquivo: nenhuma herda a mudança da anterior.
    let mutacoes: [Mutacao; 12] = [
        ("posição", |c| {
            c.malhas[0].triangulos[0].posicoes[0][0] += 1e-9
        }),
        ("uvs", |c| {
            let (m, t) = indice_do_triangulo_com_uvs(c);
            if let Some(uvs) = &mut c.malhas[m].triangulos[t].uvs {
                uvs[0][0] += 1e-9;
            }
        }),
        ("uv_para_veio", |c| {
            let (m, t) = indice_do_triangulo_com_uvs(c);
            let tri = &mut c.malhas[m].triangulos[t];
            tri.uv_para_veio = !tri.uv_para_veio;
        }),
        ("material", |c| {
            let tri = &mut c.malhas[0].triangulos[0];
            tri.material = match tri.material {
                Some(_) => None,
                None => Some(0),
            };
        }),
        ("malha.nome", |c| {
            c.malhas[0].nome.get_or_insert_with(String::new).push('x')
        }),
        ("malha.extras", |c| c.malhas[0].extras = None),
        ("nó (nome)", |c| {
            c.nos[0].nome.get_or_insert_with(String::new).push('x')
        }),
        ("materiais[0].cor_base[0]", |c| {
            c.materiais[0].cor_base[0] += 1e-9
        }),
        ("byte de textura", |c| {
            let mut v = c.texturas[0]
                .bytes
                .as_ref()
                .expect("textura com bytes")
                .to_vec();
            v[0] ^= 1;
            c.texturas[0].bytes = Some(Arc::from(v));
        }),
        ("ocorrencias", |c| {
            c.ocorrencias.push(importador::Ocorrencia {
                codigo: importador::CodigoDeOcorrencia::VerticeNaoFinito,
                no: None,
                quantidade: 1,
                dados: None,
            })
        }),
        ("mm_por_unidade", |c| c.mm_por_unidade += 1e-9),
        ("extras da cena", |c| c.extras = None),
    ];
    for (campo, mutar) in mutacoes {
        let mut cena = ler_ok(bytes.clone()).cena;
        mutar(&mut cena);
        assert_ne!(
            base,
            impressao(&cena),
            "mudar {campo} não mudou a impressão"
        );
    }
}

/// Roda um teste deste binário num processo filho e devolve as linhas da medida (tabela, impressão,
/// contagens, avisos e "não entrou"). `None` se o filho saiu com erro (caiu, sem memória, por exemplo).
fn linhas_do_filho(executavel: &Path, teste: &str, variaveis: &[(&str, &OsStr)]) -> Option<String> {
    let mut comando = std::process::Command::new(executavel);
    comando.args([
        teste,
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
    ]);
    for (nome, valor) in variaveis {
        comando.env(nome, valor);
    }
    let saida = comando.output().expect("abrir o processo filho da medida");
    if !saida.status.success() {
        return None;
    }
    let texto = format!(
        "{}{}",
        String::from_utf8_lossy(&saida.stdout),
        String::from_utf8_lossy(&saida.stderr)
    );
    let mut partes = String::new();
    for linha in texto.lines().filter(|l| {
        l.starts_with('|')
            || l.starts_with("pilha ")
            || l.starts_with("impressão ")
            || l.starts_with("contagens ")
            || l.starts_with("aviso ")
            || l.starts_with("texturas ")
            || l.starts_with("triângulos ")
            || l.contains("não entrou")
    }) {
        partes.push_str(linha);
        partes.push('\n');
    }
    Some(partes)
}

#[test]
#[ignore]
fn memoria_de_um_arquivo() {
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let Some(caminho) = std::env::var_os("LEITOR_SKP_UM_ARQUIVO") else {
        escrever_stderr("NÃO RODOU: LEITOR_SKP_UM_ARQUIVO não definida\n");
        return;
    };
    let rotulo = std::env::var("LEITOR_SKP_ROTULO").unwrap_or_else(|_| "real".to_string());
    let bytes = match std::fs::read(Path::new(&caminho)) {
        Ok(bytes) => bytes,
        Err(_) => {
            escrever_stderr(&format!("{rotulo}: não entrou (disco)\n"));
            return;
        }
    };
    let (medidas, resultado) = medir_com_resultado(bytes);
    escrever_stderr(&tabela(&rotulo, &medidas));
    let pilha = PILHA_AO_TERMINAR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    match pilha {
        // 65536 KB é o limite de 64 MiB que o teste de pilha usa.
        Some(Some(bytes_da_pilha)) => escrever_stderr(&format!(
            "pilha {rotulo}: {} KB de 65536 KB (até o fim da OpenSKP)\n",
            bytes_da_pilha / 1024
        )),
        _ => escrever_stderr(&format!("pilha {rotulo}: não medido\n")),
    }
    match resultado {
        Ok(leitura) => {
            escrever_stderr(&linhas_de_impressao(&rotulo, &leitura));
            escrever_stderr(&linha_texturas(&rotulo, &leitura));
            escrever_stderr(&linha_triangulos(&rotulo, &leitura));
        }
        Err(erro) => escrever_stderr(&format!("{rotulo}: não entrou ({})\n", categoria(&erro))),
    }
}

#[test]
#[ignore]
fn memoria_dos_arquivos_reais() {
    let Some(pasta) = std::env::var_os("LEITOR_SKP_REAIS") else {
        escrever_stderr(
            "NÃO RODOU: LEITOR_SKP_REAIS não definida; medida dos arquivos reais pulada\n",
        );
        return;
    };
    let arquivos = listar_skp(Path::new(&pasta));
    // A variável foi pedida de propósito: pasta sem .skp é erro de configuração, não um teste verde.
    assert!(
        !arquivos.is_empty(),
        "LEITOR_SKP_REAIS aponta para uma pasta sem arquivos .skp: nenhuma medida foi feita."
    );
    let executavel = std::env::current_exe().expect("caminho deste binário de teste");
    let mut relatorio =
        String::from("# Medida de memória da leitura dos arquivos reais (anônimo)\n\n");
    let mut caidos = Vec::new();
    let mut nao_entraram = Vec::new();
    for (i, caminho) in arquivos.iter().enumerate() {
        let rotulo = format!("real-{}", i + 1);
        let partes = match linhas_do_filho(
            &executavel,
            "memoria_de_um_arquivo",
            &[
                ("LEITOR_SKP_UM_ARQUIVO", caminho.as_os_str()),
                ("LEITOR_SKP_ROTULO", OsStr::new(rotulo.as_str())),
            ],
        ) {
            Some(partes) => partes,
            None => {
                caidos.push(rotulo.clone());
                format!("{rotulo}: o processo caiu (sem memória?)\n")
            }
        };
        if partes.contains("não entrou") {
            nao_entraram.push(rotulo.clone());
        }
        escrever_stderr(&partes);
        relatorio.push_str(&format!("## {rotulo}\n\n{partes}\n"));
        if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
            gravar(Path::new(&destino), &relatorio);
        }
    }
    // Reprova só depois de gravar o relatório: as medidas dos outros arquivos ficam no disco.
    assert!(
        caidos.is_empty(),
        "o processo filho caiu em: {caidos:?} (as medidas dos outros arquivos estão no relatório)"
    );
    assert!(
        nao_entraram.is_empty(),
        "arquivo real que não entrou: {nao_entraram:?} (a causa está no relatório)"
    );
}

#[test]
#[ignore]
fn impressoes_do_corpus() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/testup-2");
    let arquivos = listar_skp(&pasta);
    assert!(
        !arquivos.is_empty(),
        "o corpus público não tem .skp: {}",
        pasta.display()
    );
    let mut casos: Vec<(String, Vec<u8>)> = Vec::new();
    for caminho in &arquivos {
        let rotulo = caminho.file_name().map_or_else(
            || "corpus".to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let bytes = std::fs::read(caminho).expect("ler o .skp do corpus");
        casos.push((rotulo, bytes));
    }
    casos.push(("gerar_skp".into(), comum::gerar_skp()));
    casos.push((
        "gerar_chapa_texturizada".into(),
        comum::gerar_chapa_texturizada(),
    ));
    casos.push(("gerar_cadeia_4_3".into(), comum::gerar_cadeia(4, 3)));
    casos.push(("gerar_vff_5_50".into(), gerar_vff(5, 50)));

    let mut saida = String::new();
    for (rotulo, bytes) in casos {
        match leitor_skp::ler_como_cena(bytes, &comum::opcoes_padrao()) {
            Ok(leitura) => saida.push_str(&linhas_de_impressao(&rotulo, &leitura)),
            Err(erro) => saida.push_str(&format!("{rotulo}: não entrou ({})\n", categoria(&erro))),
        }
    }
    escrever_stderr(&saida);
    if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
        let texto = format!("# Impressões do corpus público e dos gerados\n\n{saida}");
        gravar(Path::new(&destino), &texto);
    }
}

/// Pasta temporária do gerado grande: a guarda a apaga ao sair, também em falha.
struct PastaTemporaria(PathBuf);

impl Drop for PastaTemporaria {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Gera o gerado grande (400 definições x 1000 faces) e mede a leitura dele num processo filho. O
/// gerador roda neste processo, fora da medida: gerar no mesmo processo punha o pico do gerador no
/// pico residente. Reprova se o filho cair, se a saída tiver `não entrou` ou se faltar `resultado entregue`.
#[test]
#[ignore]
fn memoria_do_gerado_grande() {
    let _trava = TRAVA.lock().unwrap_or_else(|p| p.into_inner());
    let pasta = PastaTemporaria(
        std::env::temp_dir().join(format!("leitor_skp_memoria_{}", std::process::id())),
    );
    std::fs::create_dir_all(&pasta.0).expect("criar a pasta temporária do gerado");
    let caminho = pasta.0.join("gerado.skp");
    std::fs::write(&caminho, gerar_vff(400, 1000)).expect("gravar o gerado grande");

    let executavel = std::env::current_exe().expect("caminho deste binário de teste");
    let partes = linhas_do_filho(
        &executavel,
        "memoria_de_um_arquivo",
        &[
            ("LEITOR_SKP_UM_ARQUIVO", caminho.as_os_str()),
            ("LEITOR_SKP_ROTULO", OsStr::new("gerado-grande")),
        ],
    )
    .unwrap_or_else(|| {
        panic!("o processo filho do gerado caiu (sem memória?): nenhuma medida foi feita")
    });
    escrever_stderr(&partes);
    assert!(
        !partes.contains("não entrou"),
        "a leitura do gerado grande não entrou (veja a linha acima)"
    );
    assert!(
        partes.contains("resultado entregue"),
        "faltou a linha `resultado entregue` do gerado grande"
    );
}
