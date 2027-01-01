//! Exporta a cena aberta no programa (um [`CenaVista`]) para a foto final: o `.glb`, o JSON da
//! cena e as texturas (PNG) ao lado, tudo numa pasta.
//!
//! Antes de criar a pasta, conferem-se nome, opções, câmera, triângulos e peças. Depois, a ordem é:
//! apaga o `.json` antigo, grava as texturas, o `.glb` (em blocos, direto das peças) e, por último,
//! o `.json`. Se uma gravação falha, o `.json` antigo já saiu, e o novo não chega a ser gravado.
//!
//! A origem do modelo é o alvo da câmera arredondado para múltiplo de 1000 mm em cada eixo. Assim
//! a precisão em f32 fica boa perto da câmera, e uma peça perdida longe não muda nada perto dela.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use modelo::Projecao;
use vista3d::montagem::posicao_do_canto_no_desenho;
use vista3d::realista::materiais::{LIMIAR_ESPELHO, LIMIAR_VIDRO};
use vista3d::realista::texturas::TexturaCena;
use vista3d::{Aparencia, CameraVista, CenaVista, ObjetoVista, ReferenciaObjeto, V3};

use vista3d::realista::opcoes::OpcoesRealista;

use crate::cena::{Camera, CenaRender, Saida, VERSAO_DA_CENA, para_gltf, para_gltf_direcao};
use crate::glb::{MaterialRender, PecaRender, TexturasDoMaterial, gravar_glb};
use crate::lampadas::luzes_da_foto;
use crate::luz::luz_da_cena;
use crate::texturas::{ArquivosDaTextura, Escritor, LADO_DAS_GERADAS, gravar_texturas};

/// Limite de triângulos da cena. Cada triângulo ocupa 60 bytes nas peças (3 vértices de posição,
/// 36 bytes, e 3 de UV, 24 bytes): 20 milhões dão 1,2 GB de RAM, o que cabe numa máquina de obra.
pub const LIMITE_DE_TRIANGULOS: usize = 20_000_000;

/// Limite de peças (o do leitor do adaptador).
pub const LIMITE_DE_PECAS: usize = 200_000;

/// Nomes que o Windows reserva para dispositivos: não servem de nome de arquivo.
const NOMES_RESERVADOS: [&str; 24] = [
    "con", "prn", "aux", "nul", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// O que a foto precisa além da cena.
#[derive(Clone, Debug)]
pub struct OpcoesDaFoto {
    /// Nome dos arquivos: 1 a 64 caracteres de `[a-z0-9_-]`, sem nome reservado do Windows.
    pub nome: String,
    pub saida: Saida,
    /// Câmera em mm, com Z para cima (a conversão para glTF é feita aqui).
    pub camera: CameraVista,
    /// Sol, céu e exposição, pelas mesmas opções do Realista da vista (luz em lux e cd/m²).
    pub realista: OpcoesRealista,
    /// Objetos que não bloqueiam luz (a lâmpada dentro do globo): sem sombra no Cycles, e
    /// `extras.sem_sombra` no nó do `.glb`.
    pub sem_sombra: Vec<ReferenciaObjeto>,
}

/// O que foi gravado.
#[derive(Clone, Debug, PartialEq)]
pub struct FotoExportada {
    pub cena_json: PathBuf,
    pub triangulos: usize,
    pub pecas: usize,
    /// Quantos PNG de textura foram gravados.
    pub texturas: usize,
    pub avisos: Vec<String>,
}

/// Por que a foto não sai.
#[derive(Debug)]
pub enum ErroDaFoto {
    NomeInvalido(String),
    /// Uma opção fora da faixa do adaptador; a mensagem diz o campo.
    OpcaoInvalida(String),
    CenaVazia,
    CenaGrandeDemais {
        triangulos: usize,
    },
    PecasDemais {
        pecas: usize,
    },
    VistaParalela,
    CameraInvalida(String),
    Imagem(String),
    Disco(std::io::Error),
    /// A pessoa cancelou: a exportação parou entre duas etapas (ver `exportar_para_pasta_cancelavel`).
    Cancelada,
}

impl fmt::Display for ErroDaFoto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NomeInvalido(n) => write!(
                f,
                "nome \"{n}\" inválido: use de 1 a 64 letras minúsculas, números, _ ou -, sem nome reservado do Windows"
            ),
            Self::OpcaoInvalida(m) => write!(f, "opção inválida: {m}"),
            Self::CenaVazia => f.write_str("a cena não tem triângulo para fotografar"),
            Self::CenaGrandeDemais { triangulos } => write!(
                f,
                "a cena tem {triangulos} triângulos; o máximo é {LIMITE_DE_TRIANGULOS}"
            ),
            Self::PecasDemais { pecas } => {
                write!(f, "a cena tem {pecas} peças; o máximo é {LIMITE_DE_PECAS}")
            }
            Self::VistaParalela => f.write_str("a vista é paralela; a foto usa só perspectiva"),
            Self::CameraInvalida(m) => write!(f, "câmera inválida: {m}"),
            Self::Imagem(m) => write!(f, "falha ao montar uma imagem: {m}"),
            Self::Disco(e) => write!(f, "falha ao gravar a foto: {e}"),
            Self::Cancelada => f.write_str("a foto foi cancelada"),
        }
    }
}

impl std::error::Error for ErroDaFoto {}

/// Exporta `cena` para `pasta` (criada se não existir). Ver o módulo para a ordem.
pub fn exportar_para_pasta(
    cena: &CenaVista,
    opcoes: &OpcoesDaFoto,
    pasta: &Path,
) -> Result<FotoExportada, ErroDaFoto> {
    exportar_com_lado(cena, opcoes, pasta, LADO_DAS_GERADAS)
}

/// Como [`exportar_para_pasta`], mas consulta `parar` entre as etapas: se devolver `true`, a exportação para e
/// devolve [`ErroDaFoto::Cancelada`]. Com `|| false`, a saída é a mesma de [`exportar_para_pasta`].
pub fn exportar_para_pasta_cancelavel(
    cena: &CenaVista,
    opcoes: &OpcoesDaFoto,
    pasta: &Path,
    parar: &dyn Fn() -> bool,
) -> Result<FotoExportada, ErroDaFoto> {
    exportar_com_lado_cancelavel(cena, opcoes, pasta, LADO_DAS_GERADAS, parar)
}

/// Como [`exportar_para_pasta`], com o lado das texturas geradas dado. Só os testes usam outro
/// lado que não o de [`LADO_DAS_GERADAS`] (2048 é lento em debug).
pub(crate) fn exportar_com_lado(
    cena: &CenaVista,
    opcoes: &OpcoesDaFoto,
    pasta: &Path,
    lado: u32,
) -> Result<FotoExportada, ErroDaFoto> {
    exportar_com_lado_cancelavel(cena, opcoes, pasta, lado, &|| false)
}

/// A exportação com a consulta de `parar` antes de cada gravação e entre as peças (ver `conferir_parada`).
fn exportar_com_lado_cancelavel(
    cena: &CenaVista,
    opcoes: &OpcoesDaFoto,
    pasta: &Path,
    lado: u32,
    parar: &dyn Fn() -> bool,
) -> Result<FotoExportada, ErroDaFoto> {
    conferir_nome(&opcoes.nome)?;
    conferir_opcoes(opcoes)?;
    let fov = conferir_camera(&opcoes.camera)?;
    let origem = origem_da_camera(&opcoes.camera);
    conferir_camera_no_gltf(&opcoes.camera, origem)?;
    let (finitos, pulados) = contar_triangulos(cena, origem);
    if finitos == 0 {
        return Err(ErroDaFoto::CenaVazia);
    }
    if finitos > LIMITE_DE_TRIANGULOS {
        return Err(ErroDaFoto::CenaGrandeDemais {
            triangulos: finitos,
        });
    }
    let pecas_previstas = contar_pecas(cena, origem);
    if pecas_previstas > LIMITE_DE_PECAS {
        return Err(ErroDaFoto::PecasDemais {
            pecas: pecas_previstas,
        });
    }
    conferir_parada(parar)?;
    apagar_json_antigo(pasta, &opcoes.nome)?;
    std::fs::create_dir_all(pasta).map_err(ErroDaFoto::Disco)?;
    let mut esc = Escritor::new(pasta);
    let usadas = aparencias_usadas(cena, origem);
    conferir_parada(parar)?;
    let arquivos = gravar_texturas(cena, &usadas, lado, &mut esc, parar)?;
    let luz = luz_da_cena(&opcoes.realista);
    for (nome, bytes) in &luz.arquivos {
        conferir_parada(parar)?;
        std::fs::write(pasta.join(nome), bytes).map_err(ErroDaFoto::Disco)?;
    }
    let lampadas = luzes_da_foto(&opcoes.realista.luzes, origem);
    let sem_sombra: HashSet<ReferenciaObjeto> = opcoes.sem_sombra.iter().copied().collect();
    let sem_sombra_sem_objeto = sem_sombra
        .iter()
        .filter(|r| !cena.objetos.iter().any(|o| o.referencia == **r))
        .count();
    let (pecas, triangulos) = montar_pecas(cena, &arquivos, origem, sem_sombra, parar)?;

    conferir_parada(parar)?;
    let nome_glb = format!("{}.glb", opcoes.nome);
    gravar_arquivo_glb(&pecas, &pasta.join(&nome_glb))?;
    let json = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: nome_glb,
        saida: opcoes.saida.clone(),
        camera: camera_gltf(&opcoes.camera, origem, fov, opcoes.realista.exposicao_ev),
        sol: luz.sol,
        ceu: luz.ceu,
        luzes: lampadas.luzes,
    };
    conferir_parada(parar)?;
    let cena_json = pasta.join(format!("{}.json", opcoes.nome));
    std::fs::write(&cena_json, json.para_json()).map_err(ErroDaFoto::Disco)?;

    let mut avisos = esc.avisos;
    avisos.extend(lampadas.avisos);
    if sem_sombra_sem_objeto > 0 {
        avisos.push(format!(
            "{sem_sombra_sem_objeto} referência(s) de sem_sombra não estão na cena e ficaram de fora"
        ));
    }
    if pulados > 0 {
        avisos.push(format!(
            "{pulados} triângulo(s) com coordenada não finita ficaram de fora"
        ));
    }
    Ok(FotoExportada {
        cena_json,
        triangulos,
        pecas: pecas.len(),
        texturas: esc.arquivos,
        avisos,
    })
}

/// O nome vira nome de arquivo: 1 a 64 caracteres de `[a-z0-9_-]`, e não pode ser nome reservado
/// do Windows (`con`, `nul`, `com1` …).
fn conferir_nome(nome: &str) -> Result<(), ErroDaFoto> {
    let valido = !nome.is_empty()
        && nome.len() <= 64
        && nome
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !NOMES_RESERVADOS.contains(&nome);
    if valido {
        Ok(())
    } else {
        Err(ErroDaFoto::NomeInvalido(nome.to_string()))
    }
}

/// Um número dentro da faixa, e finito (NaN e infinito são sempre inválidos).
fn no_intervalo(v: f32, a: f32, b: f32) -> bool {
    v.is_finite() && (a..=b).contains(&v)
}

/// As faixas do adaptador (`render-cycles/adaptador/main.cpp`). Erro diz o campo.
fn conferir_opcoes(o: &OpcoesDaFoto) -> Result<(), ErroDaFoto> {
    let invalida =
        |campo: &str, regra: &str| Err(ErroDaFoto::OpcaoInvalida(format!("{campo}: {regra}")));
    let s = &o.saida;
    if !(1..=16384).contains(&s.largura) {
        return invalida("saida.largura", "use de 1 a 16384");
    }
    if !(1..=16384).contains(&s.altura) {
        return invalida("saida.altura", "use de 1 a 16384");
    }
    if u64::from(s.largura) * u64::from(s.altura) > 64_000_000 {
        return invalida(
            "saida.largura x saida.altura",
            "o produto passa de 64 milhões",
        );
    }
    if !(1..=1_000_000).contains(&s.amostras) {
        return invalida("saida.amostras", "use de 1 a 1000000");
    }
    if s.semente > 4_000_000_000 {
        return invalida("saida.semente", "use de 0 a 4000000000");
    }
    if !no_intervalo(o.realista.exposicao_ev, -10.0, 25.0) {
        return invalida("exposicao_ev", "use de -10 a 25 (EV100)");
    }
    Ok(())
}

/// Devolve o ângulo vertical em graus (1 a 170). Paralela, número que não é finito, olho a menos de
/// 0,01 mm do alvo e vetor de cima de comprimento até 1e-6 são recusados.
fn conferir_camera(c: &CameraVista) -> Result<f64, ErroDaFoto> {
    let fov = match c.projecao {
        Projecao::Perspectiva { campo_de_visao } => campo_de_visao,
        Projecao::Ortogonal { .. } => return Err(ErroDaFoto::VistaParalela),
    };
    let finito = |v: V3| v.iter().all(|x| x.is_finite());
    if !finito(c.olho) || !finito(c.alvo) || !finito(c.cima) {
        return Err(ErroDaFoto::CameraInvalida(
            "há um valor que não é número".into(),
        ));
    }
    let distancia = (0..3)
        .map(|k| (c.olho[k] - c.alvo[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    if distancia < 0.01 {
        return Err(ErroDaFoto::CameraInvalida(
            "o olho está a menos de 0,01 mm do alvo".into(),
        ));
    }
    let comprimento_cima = c.cima.iter().map(|x| x * x).sum::<f64>().sqrt();
    if comprimento_cima <= 1e-6 {
        return Err(ErroDaFoto::CameraInvalida(
            "o vetor de cima tem comprimento quase zero".into(),
        ));
    }
    if !(fov.is_finite() && (1.0..=170.0).contains(&fov)) {
        return Err(ErroDaFoto::CameraInvalida(format!(
            "ângulo de {fov} graus fora de 1 a 170"
        )));
    }
    Ok(fov)
}

/// Apaga o `{nome}.json` de uma foto anterior, se existir, antes de gravar qualquer coisa.
fn apagar_json_antigo(pasta: &Path, nome: &str) -> Result<(), ErroDaFoto> {
    match std::fs::remove_file(pasta.join(format!("{nome}.json"))) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ErroDaFoto::Disco(e)),
    }
}

/// Grava o `.glb` em disco, com buffer, e confirma a gravação.
fn gravar_arquivo_glb(pecas: &[PecaRender], caminho: &Path) -> Result<(), ErroDaFoto> {
    let arquivo = File::create(caminho).map_err(ErroDaFoto::Disco)?;
    let mut saida = BufWriter::new(arquivo);
    gravar_glb(pecas, &mut saida).map_err(ErroDaFoto::Disco)?;
    saida.flush().map_err(ErroDaFoto::Disco)
}

/// Os vértices de um triângulo na posição que o desenho mostra (com o afastamento da face
/// "A demolir"). Sem afastamento, é a posição da malha. Não copia a cena.
fn vertices(o: &ObjetoVista, i: usize) -> [V3; 3] {
    o.malha.triangulos[i].map(|k| posicao_do_canto_no_desenho(o, i, k))
}

/// O triângulo `i` como sai no `.glb`: vértices com a origem subtraída, em glTF e em f32. `None` se
/// algum vértice não é finito depois da conversão, ou se a aparência tem textura e o UV não é finito.
/// Sem textura, o UV não sai no `.glb`, então não é conferido.
fn triangulo_exportavel(
    cena: &CenaVista,
    o: &ObjetoVista,
    i: usize,
    origem: V3,
) -> Option<[[f32; 3]; 3]> {
    let posicoes = vertices(o, i).map(|p| para_gltf(subtrai(p, origem)));
    let uv = o.malha.uv_do_triangulo(i, o.caixa.min);
    let id = id_valido(cena, o.malha.aparencia_do_triangulo(i));
    let sai = posicoes.iter().flatten().all(|c| c.is_finite()) && uv_exportavel(cena, id, uv);
    sai.then_some(posicoes)
}

/// Com textura (a aparência `id` aponta para uma textura da cena), o UV tem de ser finito, cru e depois
/// do giro e da escala, que é o que o `.glb` leva. Sem textura, o UV não sai e a conta é verdadeira.
fn uv_exportavel(cena: &CenaVista, id: u32, uv: [[f32; 2]; 3]) -> bool {
    let Some(a) = id
        .checked_sub(1)
        .and_then(|k| cena.aparencias.get(k as usize))
    else {
        return true;
    };
    let Some(t) = a.textura_cor.and_then(|k| cena.texturas.get(k as usize)) else {
        return true;
    };
    let veio = Veio::de(a, t);
    let finito = |p: &[f32; 2]| p.iter().all(|c| c.is_finite());
    uv.iter()
        .all(|p| finito(p) && veio.aplica(*p).iter().all(|c| c.is_finite()))
}

/// O olho e o alvo como saem no JSON (com a origem subtraída e em f32) têm de ser finitos: um número
/// grande demais para f32 vira infinito e o leitor recusaria a cena depois de gravar a pasta.
fn conferir_camera_no_gltf(c: &CameraVista, origem: V3) -> Result<(), ErroDaFoto> {
    for (campo, p) in [("camera.olho", c.olho), ("camera.alvo", c.alvo)] {
        if !para_gltf(subtrai(p, origem)).iter().all(|x| x.is_finite()) {
            return Err(ErroDaFoto::OpcaoInvalida(format!(
                "{campo}: fora da faixa de números que a cena aceita"
            )));
        }
    }
    Ok(())
}

/// (triângulos exportáveis, triângulos com número não finito).
fn contar_triangulos(cena: &CenaVista, origem: V3) -> (usize, usize) {
    let (mut finitos, mut pulados) = (0, 0);
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            if triangulo_exportavel(cena, o, i, origem).is_some() {
                finitos += 1;
            } else {
                pulados += 1;
            }
        }
    }
    (finitos, pulados)
}

/// Quantas peças a cena vai gerar, pelo mesmo critério de [`montar_pecas`]: por objeto, uma peça por
/// (aparência, e a cor do triângulo quando a aparência é 0).
fn contar_pecas(cena: &CenaVista, origem: V3) -> usize {
    let mut total = 0;
    for o in &cena.objetos {
        let mut chaves: HashSet<(u32, Option<[u8; 4]>)> = HashSet::new();
        for i in 0..o.malha.triangulos.len() {
            if triangulo_exportavel(cena, o, i, origem).is_none() {
                continue;
            }
            let id = id_valido(cena, o.malha.aparencia_do_triangulo(i));
            chaves.insert((id, (id == 0).then_some(o.malha.cores[i])));
        }
        total += chaves.len();
    }
    total
}

/// Os ids (a partir de 1) das aparências que algum triângulo exportado usa.
fn aparencias_usadas(cena: &CenaVista, origem: V3) -> HashSet<u32> {
    let mut usadas = HashSet::new();
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            if triangulo_exportavel(cena, o, i, origem).is_some() {
                let id = id_valido(cena, o.malha.aparencia_do_triangulo(i));
                if id > 0 {
                    usadas.insert(id);
                }
            }
        }
    }
    usadas
}

/// A origem do modelo: o alvo da câmera, arredondado para múltiplo de 1000 mm em cada eixo.
fn origem_da_camera(c: &CameraVista) -> V3 {
    c.alvo.map(|x| (x / 1000.0).round() * 1000.0)
}

fn subtrai(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn camera_gltf(c: &CameraVista, origem: V3, fov: f64, exposicao_ev: f32) -> Camera {
    Camera {
        olho: para_gltf(subtrai(c.olho, origem)),
        alvo: para_gltf(subtrai(c.alvo, origem)),
        cima: para_gltf_direcao(c.cima),
        campo_de_visao_graus: fov as f32,
        exposicao_ev,
    }
}

/// Aparência fora da tabela (ou 0) vira 0: "só a cor do triângulo".
fn id_valido(cena: &CenaVista, id: u32) -> u32 {
    if id >= 1 && (id as usize) <= cena.aparencias.len() {
        id
    } else {
        0
    }
}

/// A transformação do UV de uma textura: gira pelo veio (graus) e divide pela escala em mm.
#[derive(Clone, Copy, Debug)]
struct Veio {
    seno: f64,
    cosseno: f64,
    divisor: [f64; 2],
}

impl Veio {
    fn de(a: &Aparencia, t: &TexturaCena) -> Self {
        let (seno, cosseno) = match a.veio {
            Some(v) => {
                let r = f64::from(v.direcao_graus).to_radians();
                (r.sin(), r.cos())
            }
            None => (0.0, 1.0),
        };
        let escala = a.veio.map_or(0.0, |v| v.escala_mm);
        let du = if escala > 0.0 {
            escala
        } else {
            t.tamanho_mm[0].max(1.0)
        };
        let dv = t.tamanho_mm[1].max(1.0);
        Self {
            seno,
            cosseno,
            divisor: [f64::from(du), f64::from(dv)],
        }
    }

    /// Igual ao shader: `(c·u − s·v, s·u + c·v)`, depois divide por `divisor`.
    fn aplica(&self, uv: [f32; 2]) -> [f32; 2] {
        let (u, v) = (f64::from(uv[0]), f64::from(uv[1]));
        let x = self.cosseno * u - self.seno * v;
        let y = self.seno * u + self.cosseno * v;
        [(x / self.divisor[0]) as f32, (y / self.divisor[1]) as f32]
    }
}

/// Devolve `Cancelada` se `parar` pediu para parar; senão, segue. Chamada entre as etapas da exportação.
pub(crate) fn conferir_parada(parar: &dyn Fn() -> bool) -> Result<(), ErroDaFoto> {
    if parar() {
        Err(ErroDaFoto::Cancelada)
    } else {
        Ok(())
    }
}

/// Monta as peças de toda a cena, na ordem dos objetos. Devolve as peças e o total de triângulos.
/// Consulta `parar` a cada objeto: se a pessoa cancelou, devolve `Cancelada` e a exportação para aqui.
fn montar_pecas(
    cena: &CenaVista,
    arquivos: &BTreeMap<usize, ArquivosDaTextura>,
    origem: V3,
    sem_sombra: HashSet<ReferenciaObjeto>,
    parar: &dyn Fn() -> bool,
) -> Result<(Vec<PecaRender>, usize), ErroDaFoto> {
    let mut m = Montagem {
        cena,
        arquivos,
        origem,
        sem_sombra,
        pecas: Vec::new(),
        triangulos: 0,
    };
    for o in &cena.objetos {
        conferir_parada(parar)?;
        m.do_objeto(o);
    }
    Ok((m.pecas, m.triangulos))
}

struct Montagem<'a> {
    cena: &'a CenaVista,
    arquivos: &'a BTreeMap<usize, ArquivosDaTextura>,
    origem: V3,
    sem_sombra: HashSet<ReferenciaObjeto>,
    pecas: Vec<PecaRender>,
    triangulos: usize,
}

impl Montagem<'_> {
    /// Uma peça por (aparência, e a cor do triângulo quando a aparência é 0), na ordem em que
    /// os triângulos aparecem.
    fn do_objeto(&mut self, o: &ObjetoVista) {
        let mut indice: HashMap<(u32, Option<[u8; 4]>), usize> = HashMap::new();
        for i in 0..o.malha.triangulos.len() {
            let Some(tri) = triangulo_exportavel(self.cena, o, i, self.origem) else {
                continue;
            };
            let id = id_valido(self.cena, o.malha.aparencia_do_triangulo(i));
            let cor = o.malha.cores[i];
            let chave = (id, (id == 0).then_some(cor));
            let k = match indice.get(&chave) {
                Some(k) => *k,
                None => {
                    let nova = self.peca_nova(o, id, cor);
                    let k = self.pecas.len();
                    self.pecas.push(nova);
                    indice.insert(chave, k);
                    k
                }
            };
            let veio = self.veio_da_textura(id);
            let uvs = veio.map(|v| o.malha.uv_do_triangulo(i, o.caixa.min).map(|c| v.aplica(c)));
            let peca = &mut self.pecas[k];
            peca.triangulos.push(tri);
            if let Some(uvs) = uvs {
                peca.uvs.push(uvs);
            }
            self.triangulos += 1;
        }
    }

    fn peca_nova(&self, o: &ObjetoVista, id: u32, cor: [u8; 4]) -> PecaRender {
        let material = if id == 0 {
            let nome = format!("cor #{:02x}{:02x}{:02x}", cor[0], cor[1], cor[2]);
            let mut m = MaterialRender::de_srgb(nome, cor, 0.6, 0.0);
            m.cor_linear[3] = 1.0;
            m
        } else {
            self.material_da_aparencia(id)
        };
        PecaRender {
            nome: o.nome.clone(),
            material,
            triangulos: Vec::new(),
            uvs: Vec::new(),
            sem_sombra: self.sem_sombra.contains(&o.referencia),
        }
    }

    /// O material da aparência `id` (1 a n). Com textura que abriu, a cor vem dela (cor 1,0), e a
    /// rugosidade é 1,0 se há arquivo de rugosidade; sem textura, a cor base lisa, com alfa 1,0.
    fn material_da_aparencia(&self, id: u32) -> MaterialRender {
        let a = &self.cena.aparencias[id as usize - 1];
        let nome = format!("{} [{id}]", a.nome);
        // Espelho (como o Realista): metal, rugosidade 0, cor base e nenhum mapa.
        let mut m = if a.reflexo > LIMIAR_ESPELHO {
            let c = a.cor_base;
            MaterialRender::de_srgb(nome, [c[0], c[1], c[2], 255], 0.0, 1.0)
        } else {
            match self.arquivos_da_aparencia(id) {
                Some((arq, _)) => {
                    let rugosidade = arq.rugosidade_para(a.rugosidade);
                    MaterialRender {
                        nome,
                        cor_linear: [1.0; 4],
                        rugosidade: if rugosidade.is_some() {
                            1.0
                        } else {
                            a.rugosidade
                        },
                        metalico: a.metalico,
                        texturas: TexturasDoMaterial {
                            cor: arq.cor.clone(),
                            rugosidade,
                            relevo: arq.relevo.clone(),
                        },
                        emissao: [0.0; 3],
                        intensidade_emissao: 0.0,
                        transmissao: 0.0,
                    }
                }
                None => {
                    let c = a.cor_base;
                    MaterialRender::de_srgb(nome, [c[0], c[1], c[2], 255], a.rugosidade, a.metalico)
                }
            }
        };
        // Emissão por canal em 0..1, intensidade em 0..1e7, transmissão em 0..1: o que não é finito vira 0.
        m.emissao = a.emissao.map(|c| limitado(c, 1.0));
        m.intensidade_emissao = limitado(a.intensidade_emissao, 1.0e7);
        // Vidro: a transparência do Realista passa acima do limiar (abaixo, é opaco).
        m.transmissao = if a.transparencia > LIMIAR_VIDRO {
            limitado(a.transparencia, 1.0)
        } else {
            0.0
        };
        m
    }

    /// Os arquivos da textura da aparência `id`, se ela tem cor que abriu.
    fn arquivos_da_aparencia(&self, id: u32) -> Option<(&ArquivosDaTextura, usize)> {
        let a = self.cena.aparencias.get((id as usize).checked_sub(1)?)?;
        let i = a.textura_cor? as usize;
        let arq = self.arquivos.get(&i)?;
        arq.cor.as_ref()?;
        Some((arq, i))
    }

    /// O giro e a escala do UV, se a aparência `id` tem textura que abriu.
    fn veio_da_textura(&self, id: u32) -> Option<Veio> {
        let (_, i) = self.arquivos_da_aparencia(id)?;
        let a = &self.cena.aparencias[id as usize - 1];
        Some(Veio::de(a, &self.cena.texturas[i]))
    }
}

/// `x` limitado a `0..=maximo`; o que não é finito vira 0.
fn limitado(x: f32, maximo: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, maximo)
    } else {
        0.0
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Pasta que o teste criou: apagada ao sair do escopo, mesmo se o teste falhar.
    struct PastaDeTeste(PathBuf);

    impl Drop for PastaDeTeste {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl std::ops::Deref for PastaDeTeste {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for PastaDeTeste {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    fn pasta_temporaria(nome: &str) -> PastaDeTeste {
        let p =
            std::env::temp_dir().join(format!("render-cena-unit-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        PastaDeTeste(p)
    }

    /// Exportar a cozinha de exemplo com obra duas vezes dá os mesmos bytes em todos os arquivos.
    /// As texturas geradas saem em 64 (em debug, 2048 demora demais; a conta é a mesma).
    #[test]
    fn projeto_de_exemplo_com_obra_dá_os_mesmos_bytes() {
        let (cena, opcoes) = crate::cozinha::cena_do_projeto_de_exemplo(640, 360, 8);
        let (a, b) = (pasta_temporaria("det_a"), pasta_temporaria("det_b"));
        exportar_com_lado(&cena, &opcoes, &a, 64).expect("primeira exportação");
        exportar_com_lado(&cena, &opcoes, &b, 64).expect("segunda exportação");
        let mut nomes: Vec<String> = std::fs::read_dir(&a)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        nomes.sort();
        assert!(nomes.len() > 2, "tem texturas além do .glb e do .json");
        for n in &nomes {
            assert_eq!(
                std::fs::read(a.join(n)).unwrap(),
                std::fs::read(b.join(n)).unwrap(),
                "{n}"
            );
        }
    }

    /// Parar na N-ésima consulta devolve Cancelada, para todo N dentro das consultas da exportação.
    #[test]
    fn parar_na_enesima_consulta_devolve_cancelada() {
        let (cena, opcoes) = crate::cozinha::cena_do_projeto_de_exemplo(640, 360, 8);
        let contar = std::cell::Cell::new(0usize);
        let total_pasta = pasta_temporaria("contar");
        exportar_com_lado_cancelavel(&cena, &opcoes, &total_pasta, 64, &|| {
            contar.set(contar.get() + 1);
            false
        })
        .expect("sem cancelar, a exportação termina");
        let total = contar.get();
        assert!(total > 3, "{total} consultas");
        let pngs = std::fs::read_dir(&total_pasta)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".png")
            })
            .count();
        assert!(pngs > 0, "a cena de exemplo grava PNG de textura");
        // Cada objeto da cena tem de ser consultado (entre as peças), e cada PNG gravado tem a sua consulta
        // antes. Sem isso, a conta acima não pega falta.
        assert!(
            total >= cena.objetos.len() + pngs,
            "{total} consultas para {} objetos e {pngs} PNG",
            cena.objetos.len()
        );
        for n in 1..=total {
            let chamadas = std::cell::Cell::new(0usize);
            let pasta = pasta_temporaria(&format!("parar-{n}"));
            let erro = exportar_com_lado_cancelavel(&cena, &opcoes, &pasta, 64, &|| {
                chamadas.set(chamadas.get() + 1);
                chamadas.get() == n
            })
            .expect_err("parar na consulta devia cancelar");
            assert!(
                matches!(erro, ErroDaFoto::Cancelada),
                "na consulta {n} de {total}: {erro}"
            );
        }
    }

    /// Com `|| false`, a exportação cancelável dá os mesmos bytes que a de antes, arquivo por arquivo.
    #[test]
    fn parar_com_falso_da_os_mesmos_bytes() {
        let (cena, opcoes) = crate::cozinha::cena_do_projeto_de_exemplo(640, 360, 8);
        let (a, b) = (pasta_temporaria("falso_a"), pasta_temporaria("falso_b"));
        exportar_com_lado(&cena, &opcoes, &a, 64).expect("a exportação de antes");
        exportar_com_lado_cancelavel(&cena, &opcoes, &b, 64, &|| false)
            .expect("a exportação cancelável");
        let mut nomes: Vec<String> = std::fs::read_dir(&a)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        nomes.sort();
        assert!(nomes.len() > 2, "tem texturas além do .glb e do .json");
        for n in &nomes {
            assert_eq!(
                std::fs::read(a.join(n)).unwrap(),
                std::fs::read(b.join(n)).unwrap(),
                "{n} difere"
            );
        }
    }
}
