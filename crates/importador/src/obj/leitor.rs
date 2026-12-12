//! O leitor do OBJ: percorre as linhas, guarda vértices e faces e monta a cena.

use super::ErroObj;
use super::linhas::{Linhas, aparar, tokens};
use super::mtl::{DefMaterial, ler_mtl};
use crate::Acompanhamento;
use crate::candidatas::Triangulo;
use crate::cena::matriz::IDENTIDADE;
use crate::cena::{
    Cena, CenaBruta, CodigoDeOcorrencia, Eixo, ErroCena, Formato, Malha, Material, NoBruto,
    Ocorrencia, Opcoes, Textura, montar_acompanhado,
};
use crate::recursos::{ErroRecurso, Recursos};
use crate::triangular::{ErroPoligono, MAX_VERTICES, triangular};
use std::collections::HashMap;

/// Teto do trabalho de triangulação: soma, sobre as faces com mais de três lados, do
/// quadrado do número de vértices (o custo de pior caso do corte de orelhas). Dá cerca
/// de 20 mil faces de 100 vértices ou 4 faces de 7 mil vértices; acima disso é um
/// arquivo feito para travar o leitor.
const TRABALHO_MAXIMO: u64 = 200_000_000;

/// Tamanho máximo, em caracteres, do texto do gerador.
const GERADOR_MAXIMO: usize = 200;

/// Um vértice de face: posição e coordenada de textura (índices base 0).
#[derive(Clone, Copy)]
struct VerticeFace {
    posicao: usize,
    uv: Option<usize>,
}

/// Quantos caracteres de um texto inválido aparecem na mensagem de erro.
const TEXTO_MAXIMO: usize = 40;

fn cortar(texto: &[u8]) -> String {
    String::from_utf8_lossy(texto)
        .chars()
        .take(TEXTO_MAXIMO)
        .collect()
}

/// Como [`numero`], mas aceita literais IEEE não finitos (`NaN`, `inf`, estouro) para que
/// o leitor registre ocorrência de vértice/UV não finito em vez de derrubar a importação.
fn numero_ou_nao_finito(linha: usize, token: &[u8]) -> Result<f64, ErroObj> {
    std::str::from_utf8(token)
        .ok()
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|v| v.is_finite() || token.len() <= 64)
        .ok_or_else(|| ErroObj::NumeroInvalido {
            linha,
            texto: cortar(token),
        })
}

/// Converte um índice de face (base 1, ou negativo contado do fim) em índice base 0.
fn indice(linha: usize, token: &[u8], total: usize, o_que: &'static str) -> Result<usize, ErroObj> {
    let invalido = || ErroObj::IndiceInvalido {
        linha,
        texto: cortar(token),
    };
    let n: i64 = std::str::from_utf8(token)
        .ok()
        .and_then(|t| t.parse().ok())
        .ok_or_else(invalido)?;
    let fora = || ErroObj::IndiceForaDoIntervalo {
        linha,
        o_que,
        indice: n,
        total,
    };
    if n == 0 {
        return Err(invalido());
    }
    let magnitude = usize::try_from(n.unsigned_abs()).map_err(|_| fora())?;
    if magnitude > total {
        return Err(fora());
    }
    Ok(if n > 0 {
        magnitude - 1
    } else {
        total - magnitude
    })
}

fn texto_da_linha(bytes: &[u8]) -> String {
    String::from_utf8_lossy(aparar(bytes)).into_owned()
}

/// O texto antes de um comentário `#` no fim da linha. O `#` só começa comentário no
/// começo do texto ou depois de espaço em branco: grudado em outro caractere (como em
/// `1.#INF00`, o infinito do MSVC) ele faz parte do token.
fn sem_comentario(bytes: &[u8]) -> &[u8] {
    let fim = bytes
        .iter()
        .enumerate()
        .position(|(i, &b)| b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()))
        .unwrap_or(bytes.len());
    &bytes[..fim]
}

/// O nome que sobra depois de cortar o comentário do fim da linha.
fn nome_ou_nenhum(bytes: &[u8]) -> Option<String> {
    let nome = texto_da_linha(sem_comentario(bytes));
    (!nome.is_empty()).then_some(nome)
}

fn recurso_nao_suportado(diretiva: &[u8]) -> Option<String> {
    let descricao = match diretiva {
        b"curv" | b"curv2" | b"surf" | b"cstype" | b"parm" | b"trim" | b"hole" | b"scrv"
        | b"sp" | b"end" | b"bmat" | b"step" | b"deg" => "curvas ou superfícies livres",
        b"vp" => "vértices de espaço de parâmetros (curvas e superfícies livres)",
        _ => return None,
    };
    Some(format!(
        "{descricao} (diretiva \"{}\")",
        String::from_utf8_lossy(diretiva)
    ))
}

struct Leitor<'a> {
    recursos: &'a dyn Recursos,
    opcoes: &'a Opcoes,
    /// Cancelamento e progresso da leitura.
    acomp: &'a Acompanhamento,
    /// Bytes que ainda podem ser lidos de arquivos externos.
    orcamento: usize,

    posicoes: Vec<[f64; 3]>,
    uvs: Vec<[f64; 2]>,
    normais: usize,

    nomes_materiais: Vec<String>,
    indice_material: HashMap<String, usize>,
    material_atual: Option<usize>,
    definicoes: HashMap<String, DefMaterial>,
    /// Arquivos de materiais já tentados (o nome como escrito) e se foram achados.
    mtl_tentados: HashMap<String, bool>,

    objeto: Option<String>,
    grupo: Option<String>,
    atual: Vec<Triangulo>,
    nos: Vec<NoBruto>,
    malhas: Vec<Malha>,

    triangulos_lidos: usize,
    trabalho: u64,
    faces_vistas: usize,
    faces_invalidas: usize,
    /// Faces com menos de três vértices (puladas).
    faces_curtas: usize,
    avisos: Vec<String>,
    ocorrencias: Vec<Ocorrencia>,
    vertices_nao_finitos: u64,
    uvs_nao_finitas: u64,
    gerador: Option<String>,

    // Memória reaproveitada entre as faces.
    vertices_da_face: Vec<VerticeFace>,
    pontos_da_face: Vec<[f64; 3]>,
}

/// Lê o arquivo OBJ e monta a cena.
pub(super) fn ler(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroObj> {
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    acomp.etapa("Lendo o arquivo", 0);
    let limites = &opcoes.limites;
    if bytes.len() > limites.tamanho_max_bytes {
        return Err(ErroCena::LimiteExcedido {
            limite: "o tamanho do arquivo, em bytes,",
            valor: bytes.len() as u64,
            maximo: limites.tamanho_max_bytes as u64,
        }
        .into());
    }
    let unidade = opcoes.mm_por_unidade_padrao;
    if !(unidade.is_finite() && unidade > 0.0) {
        return Err(ErroObj::UnidadePadraoInvalida { valor: unidade });
    }
    let mut leitor = Leitor {
        recursos,
        opcoes,
        acomp,
        orcamento: limites.tamanho_max_bytes - bytes.len(),
        posicoes: Vec::new(),
        uvs: Vec::new(),
        normais: 0,
        nomes_materiais: Vec::new(),
        indice_material: HashMap::new(),
        material_atual: None,
        definicoes: HashMap::new(),
        mtl_tentados: HashMap::new(),
        objeto: None,
        grupo: None,
        atual: Vec::new(),
        nos: Vec::new(),
        malhas: Vec::new(),
        triangulos_lidos: 0,
        trabalho: 0,
        faces_vistas: 0,
        faces_invalidas: 0,
        faces_curtas: 0,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        vertices_nao_finitos: 0,
        uvs_nao_finitas: 0,
        gerador: None,
        vertices_da_face: Vec::new(),
        pontos_da_face: Vec::new(),
    };
    leitor.percorrer(bytes)?;
    leitor.concluir()
}

impl Leitor<'_> {
    fn percorrer(&mut self, bytes: &[u8]) -> Result<(), ErroObj> {
        let mut primeira = true;
        for (numero_da_linha, linha) in Linhas::novas(bytes) {
            if numero_da_linha & 4095 == 0 && self.acomp.cancelado() {
                return Err(ErroCena::Cancelado.into());
            }
            let linha = aparar(&linha);
            if linha.is_empty() {
                continue;
            }
            if let Some(comentario) = linha.strip_prefix(b"#") {
                if primeira {
                    let texto: String = String::from_utf8_lossy(comentario)
                        .trim()
                        .chars()
                        .take(GERADOR_MAXIMO)
                        .collect();
                    self.gerador = (!texto.is_empty()).then_some(texto);
                }
                primeira = false;
                continue;
            }
            primeira = false;
            self.linha(numero_da_linha, linha)?;
        }
        Ok(())
    }

    fn linha(&mut self, n: usize, linha: &[u8]) -> Result<(), ErroObj> {
        let fim = linha
            .iter()
            .position(|b| b.is_ascii_whitespace())
            .unwrap_or(linha.len());
        let (diretiva, resto) = linha.split_at(fim);
        match diretiva {
            b"v" => self.vertice(n, resto),
            b"vt" => self.textura(n, resto),
            b"vn" => {
                self.normais += 1;
                Ok(())
            }
            b"f" => self.face(n, resto),
            b"o" => {
                self.fechar_no()?;
                self.objeto = nome_ou_nenhum(resto);
                self.grupo = None;
                Ok(())
            }
            b"g" => {
                self.fechar_no()?;
                self.grupo = nome_ou_nenhum(resto);
                Ok(())
            }
            b"usemtl" => {
                self.material_atual = match nome_ou_nenhum(resto) {
                    Some(nome) => Some(self.indice_do_material(nome)?),
                    None => None,
                };
                Ok(())
            }
            b"mtllib" => self.mtllib(resto),
            outra => match recurso_nao_suportado(outra) {
                Some(o_que) => Err(ErroObj::RecursoNaoSuportado { linha: n, o_que }),
                None => Ok(()),
            },
        }
    }

    /// O índice do material de nome `nome`; um nome novo conta contra `max_nos`.
    fn indice_do_material(&mut self, nome: String) -> Result<usize, ErroObj> {
        if let Some(&indice) = self.indice_material.get(&nome) {
            return Ok(indice);
        }
        let maximo = self.opcoes.limites.max_nos;
        if self.nomes_materiais.len() >= maximo {
            return Err(ErroCena::LimiteExcedido {
                limite: "o número de materiais",
                valor: self.nomes_materiais.len() as u64 + 1,
                maximo: maximo as u64,
            }
            .into());
        }
        let indice = self.nomes_materiais.len();
        self.indice_material.insert(nome.clone(), indice);
        self.nomes_materiais.push(nome);
        Ok(indice)
    }

    fn vertice(&mut self, n: usize, resto: &[u8]) -> Result<(), ErroObj> {
        let mut valores = [0.0f64; 3];
        let mut quantos = 0;
        for token in tokens(sem_comentario(resto)) {
            let valor = numero_ou_nao_finito(n, token)?;
            if quantos < 3 {
                valores[quantos] = valor;
            }
            quantos += 1;
        }
        if quantos < 3 {
            return Err(ErroObj::LinhaIncompleta {
                linha: n,
                diretiva: "v",
            });
        }
        if valores.iter().any(|v| !v.is_finite()) {
            self.vertices_nao_finitos += 1;
        }
        self.posicoes.push(valores);
        Ok(())
    }

    fn textura(&mut self, n: usize, resto: &[u8]) -> Result<(), ErroObj> {
        let mut valores = [0.0f64; 2];
        let mut quantos = 0;
        for token in tokens(sem_comentario(resto)) {
            let valor = numero_ou_nao_finito(n, token)?;
            if quantos < 2 {
                valores[quantos] = valor;
            }
            quantos += 1;
        }
        if quantos < 1 {
            return Err(ErroObj::LinhaIncompleta {
                linha: n,
                diretiva: "vt",
            });
        }
        if valores.iter().any(|v| !v.is_finite()) {
            self.uvs_nao_finitas += 1;
        }
        self.uvs.push(valores);
        Ok(())
    }

    fn face(&mut self, n: usize, resto: &[u8]) -> Result<(), ErroObj> {
        self.faces_vistas += 1;
        let mut vertices = std::mem::take(&mut self.vertices_da_face);
        vertices.clear();
        let resultado = self.ler_vertices_da_face(n, resto, &mut vertices);
        let resultado = resultado.and_then(|()| self.triangular_face(&vertices));
        self.vertices_da_face = vertices;
        resultado
    }

    fn ler_vertices_da_face(
        &self,
        n: usize,
        resto: &[u8],
        vertices: &mut Vec<VerticeFace>,
    ) -> Result<(), ErroObj> {
        for token in tokens(sem_comentario(resto)) {
            if vertices.len() >= MAX_VERTICES {
                return Err(ErroObj::FaceGrandeDemais {
                    linha: n,
                    maximo: MAX_VERTICES,
                });
            }
            let mut partes = token.split(|&b| b == b'/');
            let posicao = indice(
                n,
                partes.next().unwrap_or_default(),
                self.posicoes.len(),
                "vértice",
            )?;
            let uv = match partes.next() {
                Some([]) | None => None,
                Some(t) => Some(indice(n, t, self.uvs.len(), "coordenada de textura")?),
            };
            match partes.next() {
                Some([]) | None => {}
                Some(t) => {
                    indice(n, t, self.normais, "normal")?;
                }
            }
            if partes.next().is_some() {
                return Err(ErroObj::IndiceInvalido {
                    linha: n,
                    texto: cortar(token),
                });
            }
            vertices.push(VerticeFace { posicao, uv });
        }
        Ok(())
    }

    fn triangular_face(&mut self, vertices: &[VerticeFace]) -> Result<(), ErroObj> {
        if vertices.len() < 3 {
            self.faces_curtas += 1;
            return Ok(());
        }
        let maximo = self.opcoes.limites.max_triangulos_lidos;
        let novos = vertices.len() - 2;
        if self.triangulos_lidos.saturating_add(novos) > maximo {
            return Err(ErroCena::LimiteExcedido {
                limite: "o número de triângulos lidos",
                valor: self.triangulos_lidos.saturating_add(novos) as u64,
                maximo: maximo as u64,
            }
            .into());
        }
        if vertices.len() == 3 {
            self.acrescentar([0, 1, 2], vertices);
            return Ok(());
        }
        let custo = (vertices.len() as u64) * (vertices.len() as u64);
        self.trabalho = self.trabalho.saturating_add(custo);
        if self.trabalho > TRABALHO_MAXIMO {
            return Err(ErroCena::LimiteExcedido {
                limite: "o trabalho de triangulação das faces",
                valor: self.trabalho,
                maximo: TRABALHO_MAXIMO,
            }
            .into());
        }
        let mut pontos = std::mem::take(&mut self.pontos_da_face);
        pontos.clear();
        pontos.extend(vertices.iter().map(|v| self.posicoes[v.posicao]));
        let resultado = triangular(&pontos);
        self.pontos_da_face = pontos;
        match resultado {
            Ok(triangulos) => {
                for t in triangulos {
                    self.acrescentar(t, vertices);
                }
            }
            Err(ErroPoligono::Degenerado | ErroPoligono::NaoSimples) => {
                self.faces_invalidas += 1;
            }
        }
        Ok(())
    }

    /// Acrescenta ao nó atual o triângulo com os vértices `indices` (da face).
    fn acrescentar(&mut self, indices: [usize; 3], vertices: &[VerticeFace]) {
        let v = indices.map(|i| vertices[i]);
        let uvs = match (self.material_atual, v.map(|v| v.uv)) {
            (Some(_), [Some(a), Some(b), Some(c)]) => Some([self.uvs[a], self.uvs[b], self.uvs[c]]),
            _ => None,
        };
        self.atual.push(Triangulo {
            posicoes: v.map(|v| self.posicoes[v.posicao]),
            uvs,
            uv_para_veio: true,
            material: self.material_atual,
        });
        self.triangulos_lidos += 1;
    }

    /// Fecha o nó em andamento (se tem triângulos) com o nome do objeto e do grupo.
    fn fechar_no(&mut self) -> Result<(), ErroObj> {
        if self.atual.is_empty() {
            return Ok(());
        }
        let maximo = self.opcoes.limites.max_nos;
        if self.nos.len() >= maximo {
            return Err(ErroCena::LimiteExcedido {
                limite: "o número de nós",
                valor: self.nos.len() as u64 + 1,
                maximo: maximo as u64,
            }
            .into());
        }
        let nome = match (&self.objeto, &self.grupo) {
            (Some(o), Some(g)) => Some(format!("{o}/{g}")),
            (Some(nome), None) | (None, Some(nome)) => Some(nome.clone()),
            (None, None) => None,
        };
        self.malhas.push(Malha {
            nome: nome.clone(),
            triangulos: std::mem::take(&mut self.atual),
            extras: None,
        });
        self.nos.push(NoBruto {
            nome,
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            malha: Some(self.malhas.len() - 1),
            extras: None,
        });
        Ok(())
    }

    // -- materiais ---------------------------------------------------------------

    /// `mtllib a.mtl [b.mtl ...]`. O resto da linha também é tentado como um nome só
    /// (nomes com espaço); se ele existe, vale só ele.
    fn mtllib(&mut self, resto: &[u8]) -> Result<(), ErroObj> {
        let texto = texto_da_linha(sem_comentario(resto));
        let nomes: Vec<&str> = texto.split_whitespace().collect();
        if nomes.len() > 1 && self.carregar_mtl(&texto, false)? {
            return Ok(());
        }
        for nome in nomes {
            self.carregar_mtl(nome, true)?;
        }
        Ok(())
    }

    /// Lê um arquivo de materiais (uma vez só por nome). Devolve se o achou.
    fn carregar_mtl(&mut self, nome: &str, avisar: bool) -> Result<bool, ErroObj> {
        if let Some(&achou) = self.mtl_tentados.get(nome) {
            return Ok(achou);
        }
        let achado = self.ler_recurso(nome)?;
        self.mtl_tentados.insert(nome.to_string(), achado.is_some());
        let Some((lido_como, bytes)) = achado else {
            if avisar {
                self.avisos.push(format!(
                    "O arquivo de materiais \"{nome}\" não foi encontrado; os materiais ficaram só com o nome."
                ));
            }
            return Ok(false);
        };
        let mtl = ler_mtl(&bytes);
        if mtl.ignoradas > 0 {
            self.avisos.push(format!(
                "{} linha(s) do arquivo de materiais \"{lido_como}\" estavam mal formadas e foram ignoradas.",
                mtl.ignoradas
            ));
        }
        for (nome, definicao) in mtl.materiais {
            self.definicoes.entry(nome).or_insert(definicao);
        }
        Ok(true)
    }

    /// Pede o arquivo a `Recursos`; se falhar, tenta só o nome do arquivo sem as pastas.
    /// Passar do orçamento de bytes é erro; qualquer outra falha é "não achei".
    fn ler_recurso(&mut self, nome: &str) -> Result<Option<(String, Vec<u8>)>, ErroObj> {
        let sem_pastas = nome.rsplit(['/', '\\']).next().unwrap_or(nome);
        let mut candidatos = vec![nome];
        if sem_pastas != nome {
            candidatos.push(sem_pastas);
        }
        for candidato in candidatos.into_iter().filter(|c| !c.is_empty()) {
            match self.recursos.ler(candidato, self.orcamento) {
                Ok(bytes) => {
                    self.orcamento = self.orcamento.saturating_sub(bytes.len());
                    return Ok(Some((candidato.to_string(), bytes)));
                }
                Err(erro @ ErroRecurso::GrandeDemais { .. }) => {
                    return Err(ErroObj::Recurso {
                        nome: candidato.to_string(),
                        erro,
                    });
                }
                Err(_) => {}
            }
        }
        Ok(None)
    }

    // -- fim ----------------------------------------------------------------------

    fn concluir(mut self) -> Result<Cena, ErroObj> {
        self.fechar_no()?;

        // Materiais (na ordem do primeiro `usemtl`) e texturas (uma por arquivo).
        let mut materiais = Vec::with_capacity(self.nomes_materiais.len());
        let mut texturas: Vec<Textura> = Vec::new();
        let mut textura_do_arquivo: HashMap<String, usize> = HashMap::new();
        let mut uvs_servem = Vec::with_capacity(self.nomes_materiais.len());
        for nome in &self.nomes_materiais {
            let definicao = self.definicoes.get(nome);
            let textura = definicao.and_then(|d| d.textura.as_ref()).map(|arquivo| {
                *textura_do_arquivo
                    .entry(arquivo.clone())
                    .or_insert_with(|| {
                        texturas.push(Textura {
                            nome: None,
                            arquivo: Some(arquivo.clone()),
                            bytes: None,
                        });
                        texturas.len() - 1
                    })
            });
            let cor_base = definicao.map_or([1.0; 4], |d| [d.cor[0], d.cor[1], d.cor[2], d.alfa]);
            let opacidade = if cor_base[3].is_finite() {
                cor_base[3].clamp(0.0, 1.0)
            } else {
                1.0
            };
            if opacidade < 0.99 {
                self.ocorrencias.push(Ocorrencia {
                    codigo: CodigoDeOcorrencia::TransparenciaNoMaterial,
                    no: None,
                    quantidade: 1,
                    dados: Some(serde_json::json!({
                        "material": materiais.len(),
                        "opacidade": opacidade,
                    })),
                });
            }
            uvs_servem.push(textura.is_some() && definicao.is_some_and(|d| d.u_confiavel));
            materiais.push(Material {
                nome: Some(nome.clone()),
                cor_base,
                textura_cor_base: textura,
                opacidade,
                vidro: false,
                extras: None,
            });
        }
        // As coordenadas de textura só valem para material com textura confiável.
        for malha in &mut self.malhas {
            for triangulo in &mut malha.triangulos {
                let serve = triangulo.material.is_some_and(|m| uvs_servem[m]);
                if !serve {
                    triangulo.uvs = None;
                }
            }
        }
        // O OBJ põe a origem da textura embaixo; a cena usa a do glTF (em cima).
        crate::cena::inverter_v_dos_uvs(&mut self.malhas);
        // As imagens: o arquivo de cada textura (`map_Kd`) é lido pelo mesmo `Recursos` do `.mtl`.
        crate::imagens::carregar_arquivos(
            &mut texturas,
            self.recursos,
            &mut self.orcamento,
            &mut self.avisos,
            &mut self.ocorrencias,
        );
        if self.vertices_nao_finitos > 0 {
            self.ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::VerticeNaoFinito,
                no: None,
                quantidade: self.vertices_nao_finitos,
                dados: None,
            });
        }
        if self.uvs_nao_finitas > 0 {
            self.ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::UvNaoFinita,
                no: None,
                quantidade: self.uvs_nao_finitas,
                dados: None,
            });
        }

        if self.faces_invalidas > 0 {
            let n = self.faces_invalidas;
            self.avisos.push(if n == 1 {
                "1 face inválida (degenerada ou com o contorno cruzado) foi ignorada na leitura do arquivo OBJ."
                    .to_string()
            } else {
                format!(
                    "{n} faces inválidas (degeneradas ou com o contorno cruzado) foram ignoradas na leitura do arquivo OBJ."
                )
            });
        }
        if self.faces_curtas > 0 {
            let n = self.faces_curtas;
            self.avisos.push(if n == 1 {
                "1 face com menos de 3 vértices foi ignorada na leitura do arquivo OBJ.".to_string()
            } else {
                format!(
                    "{n} faces com menos de 3 vértices foram ignoradas na leitura do arquivo OBJ."
                )
            });
        }
        if self.faces_vistas == 0 {
            self.avisos
                .push("O arquivo OBJ não tem nenhuma face; não há peças para medir.".to_string());
        }

        let raizes = (0..self.nos.len()).collect();
        let bruta = CenaBruta {
            formato: Formato::Obj,
            nos: self.nos,
            raizes,
            malhas: self.malhas,
            materiais,
            texturas,
            mm_por_unidade: self.opcoes.mm_por_unidade_padrao,
            unidade_informada: false,
            eixo_para_cima: Eixo::Y,
            avisos: self.avisos,
            ocorrencias: self.ocorrencias,
            gerador: self.gerador,
            extras: None,
        };
        Ok(montar_acompanhado(bruta, self.opcoes, self.acomp)?)
    }
}
