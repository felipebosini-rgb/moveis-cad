//! Exporta a cena aberta no programa (um [`CenaVista`]) para a foto final: o `.glb`, o JSON da
//! cena e as texturas (PNG) ao lado, tudo numa pasta.
//!
//! As conferências de nome, câmera e cena são feitas **antes** de criar a pasta. A ordem de
//! gravação é: texturas, `.glb`, e por último o `.json`.
//!
//! A origem do modelo é o centro da caixa das peças exportadas, arredondado para múltiplo de
//! 1000 mm: obra com coordenada de topografia perde precisão em f32, e isso tira o deslocamento.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use modelo::Projecao;
use vista3d::montagem::cena_do_desenho;
use vista3d::realista::texturas::TexturaCena;
use vista3d::{Aparencia, Caixa3, CameraVista, CenaVista, ObjetoVista, V3};

use crate::cena::{
    Camera, CenaRender, Ceu, Saida, Sol, VERSAO_DA_CENA, para_gltf, para_gltf_direcao,
};
use crate::glb::{MaterialRender, PecaRender, TexturasDoMaterial, escrever_glb};
use crate::texturas::{ArquivosDaTextura, Escritor, LADO_DAS_GERADAS, gravar_texturas};

/// Limite de triângulos da cena (o do leitor do adaptador: garante menos de 4 GiB no `.glb`).
pub const LIMITE_DE_TRIANGULOS: usize = 50_000_000;

/// O que a foto precisa além da cena.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesDaFoto {
    /// Nome dos arquivos: 1 a 64 caracteres de `[a-z0-9_-]`.
    pub nome: String,
    pub saida: Saida,
    /// Câmera em mm, com Z para cima (a conversão para glTF é feita aqui).
    pub camera: CameraVista,
    pub exposicao_ev: f32,
    /// Sol e céu já no espaço glTF (direção como o JSON grava).
    pub sol: Sol,
    pub ceu: Ceu,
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
    CenaVazia,
    CenaGrandeDemais { triangulos: usize },
    VistaParalela,
    CameraInvalida(String),
    Imagem(String),
    Disco(std::io::Error),
}

impl fmt::Display for ErroDaFoto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NomeInvalido(n) => write!(
                f,
                "nome \"{n}\" inválido: use de 1 a 64 letras minúsculas, números, _ ou -"
            ),
            Self::CenaVazia => f.write_str("a cena não tem triângulo para fotografar"),
            Self::CenaGrandeDemais { triangulos } => write!(
                f,
                "a cena tem {triangulos} triângulos; o máximo é {LIMITE_DE_TRIANGULOS}"
            ),
            Self::VistaParalela => f.write_str("a vista é paralela; a foto usa só perspectiva"),
            Self::CameraInvalida(m) => write!(f, "câmera inválida: {m}"),
            Self::Imagem(m) => write!(f, "falha ao montar uma imagem: {m}"),
            Self::Disco(e) => write!(f, "falha ao gravar a foto: {e}"),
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

/// Como [`exportar_para_pasta`], com o lado das texturas geradas dado. Só os testes usam outro
/// lado que não o de [`LADO_DAS_GERADAS`] (2048 é lento em debug).
pub(crate) fn exportar_com_lado(
    cena: &CenaVista,
    opcoes: &OpcoesDaFoto,
    pasta: &Path,
    lado: u32,
) -> Result<FotoExportada, ErroDaFoto> {
    conferir_nome(&opcoes.nome)?;
    let fov = conferir_camera(&opcoes.camera)?;
    let desenho = cena_do_desenho(cena);
    let cena = desenho.as_ref().unwrap_or(cena);
    let (finitos, pulados) = contar_triangulos(cena);
    if finitos == 0 {
        return Err(ErroDaFoto::CenaVazia);
    }
    if finitos > LIMITE_DE_TRIANGULOS {
        return Err(ErroDaFoto::CenaGrandeDemais {
            triangulos: finitos,
        });
    }
    let origem = origem_da_cena(cena);

    std::fs::create_dir_all(pasta).map_err(ErroDaFoto::Disco)?;
    let mut esc = Escritor::new(pasta);
    let arquivos = gravar_texturas(cena, lado, &mut esc)?;
    let (pecas, triangulos) = montar_pecas(cena, &arquivos, origem);

    let nome_glb = format!("{}.glb", opcoes.nome);
    std::fs::write(pasta.join(&nome_glb), escrever_glb(&pecas)).map_err(ErroDaFoto::Disco)?;
    let json = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: nome_glb,
        saida: opcoes.saida.clone(),
        camera: camera_gltf(&opcoes.camera, origem, fov, opcoes.exposicao_ev),
        sol: opcoes.sol.clone(),
        ceu: opcoes.ceu.clone(),
    };
    let cena_json = pasta.join(format!("{}.json", opcoes.nome));
    std::fs::write(&cena_json, json.para_json()).map_err(ErroDaFoto::Disco)?;

    let mut avisos = esc.avisos;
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

/// O nome vira nome de arquivo: 1 a 64 caracteres de `[a-z0-9_-]`.
fn conferir_nome(nome: &str) -> Result<(), ErroDaFoto> {
    let valido = !nome.is_empty()
        && nome.len() <= 64
        && nome
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if valido {
        Ok(())
    } else {
        Err(ErroDaFoto::NomeInvalido(nome.to_string()))
    }
}

/// Devolve o ângulo vertical em graus (1 a 170). Paralela, número que não é finito, olho igual ao
/// alvo e vetor de cima zero são recusados.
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
    if c.olho == c.alvo {
        return Err(ErroDaFoto::CameraInvalida("o olho está no alvo".into()));
    }
    if c.cima == [0.0; 3] {
        return Err(ErroDaFoto::CameraInvalida("o vetor de cima é zero".into()));
    }
    if !(fov.is_finite() && (1.0..=170.0).contains(&fov)) {
        return Err(ErroDaFoto::CameraInvalida(format!(
            "ângulo de {fov} graus fora de 1 a 170"
        )));
    }
    Ok(fov)
}

/// Os três vértices do triângulo `i`, se todos os números são finitos.
fn triangulo_finito(o: &ObjetoVista, i: usize) -> Option<[V3; 3]> {
    let v = o.malha.vertices_do_triangulo(i);
    v.iter()
        .all(|p| p.iter().all(|c| c.is_finite()))
        .then_some(v)
}

/// (triângulos exportáveis, triângulos com número não finito).
fn contar_triangulos(cena: &CenaVista) -> (usize, usize) {
    let (mut finitos, mut pulados) = (0, 0);
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            if triangulo_finito(o, i).is_some() {
                finitos += 1;
            } else {
                pulados += 1;
            }
        }
    }
    (finitos, pulados)
}

/// O centro da caixa dos triângulos exportados, arredondado para múltiplo de 1000 mm.
fn origem_da_cena(cena: &CenaVista) -> V3 {
    let mut caixa = Caixa3::VAZIA;
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            if let Some(tri) = triangulo_finito(o, i) {
                for p in tri {
                    caixa.incluir(p);
                }
            }
        }
    }
    let mut origem = [0.0; 3];
    for (k, o) in origem.iter_mut().enumerate() {
        let centro = (caixa.min[k] + caixa.max[k]) / 2.0;
        *o = (centro / 1000.0).round() * 1000.0;
    }
    origem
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

/// Monta as peças de toda a cena, na ordem dos objetos. Devolve as peças e o total de triângulos.
fn montar_pecas(
    cena: &CenaVista,
    arquivos: &BTreeMap<usize, ArquivosDaTextura>,
    origem: V3,
) -> (Vec<PecaRender>, usize) {
    let mut m = Montagem {
        cena,
        arquivos,
        origem,
        pecas: Vec::new(),
        triangulos: 0,
    };
    for o in &cena.objetos {
        m.do_objeto(o);
    }
    (m.pecas, m.triangulos)
}

struct Montagem<'a> {
    cena: &'a CenaVista,
    arquivos: &'a BTreeMap<usize, ArquivosDaTextura>,
    origem: V3,
    pecas: Vec<PecaRender>,
    triangulos: usize,
}

impl Montagem<'_> {
    /// Uma peça por (aparência, e a cor do triângulo quando a aparência é 0), na ordem em que
    /// os triângulos aparecem.
    fn do_objeto(&mut self, o: &ObjetoVista) {
        let mut indice: HashMap<(u32, Option<[u8; 4]>), usize> = HashMap::new();
        for i in 0..o.malha.triangulos.len() {
            let Some(tri) = triangulo_finito(o, i) else {
                continue;
            };
            let id = self.id_valido(o.malha.aparencia_do_triangulo(i));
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
            let uv = self.veio_da_textura(id);
            let uvs = uv.map(|v| o.malha.uv_do_triangulo(i, o.caixa.min).map(|c| v.aplica(c)));
            let peca = &mut self.pecas[k];
            peca.triangulos
                .push(tri.map(|p| para_gltf(subtrai(p, self.origem))));
            if let Some(uvs) = uvs {
                peca.uvs.push(uvs);
            }
            self.triangulos += 1;
        }
    }

    /// Aparência fora da tabela (ou 0) vira 0: "só a cor do triângulo".
    fn id_valido(&self, id: u32) -> u32 {
        if id >= 1 && (id as usize) <= self.cena.aparencias.len() {
            id
        } else {
            0
        }
    }

    fn peca_nova(&self, o: &ObjetoVista, id: u32, cor: [u8; 4]) -> PecaRender {
        let material = if id == 0 {
            let nome = format!("{} #{:02x}{:02x}{:02x}", o.nome, cor[0], cor[1], cor[2]);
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
        }
    }

    /// O material da aparência `id` (1 a n). Com textura que abriu, a cor vem dela (cor 1,0), e a
    /// rugosidade é 1,0 se há arquivo de rugosidade; sem textura, a cor base lisa, com alfa 1,0.
    fn material_da_aparencia(&self, id: u32) -> MaterialRender {
        let a = &self.cena.aparencias[id as usize - 1];
        let nome = format!("{} [{id}]", a.nome);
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
                }
            }
            None => {
                let c = a.cor_base;
                MaterialRender::de_srgb(nome, [c[0], c[1], c[2], 255], a.rugosidade, a.metalico)
            }
        }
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

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("render-cena-unit-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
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
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }
}
