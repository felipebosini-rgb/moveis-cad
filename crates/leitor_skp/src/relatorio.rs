//! O que um arquivo .skp lido contém e o que a leitura encontrou pelo caminho.

use std::collections::HashMap;
use std::time::Duration;

use importador::candidatas::Candidata;
use openskp::InstancedScene;
use openskp::instanced_scene::InstancedNode;

/// Relatório de um arquivo lido. Os contadores vêm da OpenSKP (`ler_bytes`); os de chapas e de
/// veio vêm do importador (`ler_como_cena`) e ficam zerados quando só houve leitura.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Relatorio {
    /// Tamanho do arquivo, em bytes.
    pub tamanho_arquivo: u64,
    /// Versão do formato, em texto: `VFF (versão 2021 ou mais nova), versão 21.0.x` ou
    /// `clássico (até a versão 2020), versão 17.0.x`. Quando o cabeçalho não traz número de versão,
    /// diz isso (`versão não informada no cabeçalho (tratado como VFF)`).
    pub versao: String,
    /// `true` para o formato clássico (MFC, versões até 20). `false` para o VFF (2021+) **e** para
    /// arquivo sem número de versão no cabeçalho, que a OpenSKP trata como VFF: esse caso se vê em
    /// [`Relatorio::versao`].
    pub classico: bool,
    /// Definições de geometria (malhas de definição de componente ou grupo).
    pub definicoes: usize,
    /// Definições de curva (arcos, círculos e polilinhas de curva).
    pub curvas: usize,
    /// Instâncias: nós da hierarquia, sem a raiz.
    pub instancias: usize,
    /// Triângulos das definições (cada geometria contada uma vez).
    pub triangulos: u64,
    /// Das `triangulos`, quantos são a cópia do verso de uma face (a OpenSKP emite o verso à parte).
    pub triangulos_verso: u64,
    /// Triângulos contando cada instância (o que o modelo tem ao ser colocado no espaço).
    pub triangulos_expandidos: u64,
    /// Primitivas (uma por material dentro de uma definição).
    pub primitivas: usize,
    /// Primitivas cujo material tem textura de cor base (as que podem ter UV útil para o veio).
    pub primitivas_texturizadas: usize,
    /// Triângulos das primitivas texturizadas, nas definições.
    pub triangulos_texturizados: u64,
    /// Materiais.
    pub materiais: usize,
    /// Materiais com textura de cor base.
    pub materiais_com_textura: usize,
    /// Texturas embutidas.
    pub texturas: usize,
    /// Bytes somados das texturas embutidas.
    pub bytes_texturas: u64,
    /// Avisos da OpenSKP, em ordem alfabética e sem repetição. No máximo 100: ficam os 100 menores; ver
    /// `avisos_omitidos`.
    pub avisos: Vec<String>,
    /// Avisos que não couberam em `avisos`.
    pub avisos_omitidos: usize,
    /// Tempo de ler o arquivo do disco. `None` em [`ler_bytes`](crate::ler_bytes).
    pub tempo_disco: Option<Duration>,
    /// Tempo da leitura da OpenSKP (monta a cena com instâncias).
    pub tempo_leitura: Duration,
    /// Tempo da conversão para a cena do importador (a direta, e a montagem das medidas). `None` fora de
    /// `ler_como_cena`. Não inclui GLB: o caminho pelo GLB só existe para comparação.
    pub tempo_conversao: Option<Duration>,
    /// Triângulos de **frente** na cena do importador (as malhas, sem contar instâncias). O verso não entra:
    /// ele fica em `extras.skp.verso`, então a conta é só a frente.
    pub triangulos_importador: u64,
    /// Triângulos da cena do importador que chegaram com UV (`uvs` preenchido).
    pub triangulos_importador_com_uv: u64,
    /// Chapas candidatas (nós com malha de um corpo só, ou corpos soltos de uma malha).
    pub chapas_candidatas: usize,
    /// Chapas candidatas com veio deduzido.
    pub chapas_com_veio: usize,
    /// Por que o arquivo foi lido inteiro de uma vez, e não uma peça por vez. `None`: foi lido em peças.
    /// Texto fixo do código, nunca conteúdo do arquivo.
    pub leitura_inteira: Option<&'static str>,
}

impl Relatorio {
    /// Preenche os contadores da cena da OpenSKP: definições, instâncias, triângulos e texturas.
    pub(crate) fn contar(&mut self, cena: &InstancedScene) {
        self.definicoes = cena.mesh_resources.len();
        self.curvas = cena.curve_resources.len();
        self.materiais = cena.gltf_materials.len();
        self.materiais_com_textura = cena
            .gltf_materials
            .iter()
            .filter(|m| m.pbr_metallic_roughness.base_color_texture.is_some())
            .count();
        self.texturas = cena.textures.len();
        self.bytes_texturas = cena.textures.iter().map(|t| t.data.len() as u64).sum();

        // Triângulos de cada definição, por identificador: a hierarquia consulta isto em cada nó.
        let mut por_definicao: HashMap<&str, u64> = HashMap::new();
        for recurso in &cena.mesh_resources {
            let mut total = 0u64;
            for primitiva in &recurso.primitives {
                let tris = primitiva.indices.len() as u64 / 3;
                total += tris;
                self.triangulos_verso += primitiva.back_triangles.len() as u64;
                self.primitivas += 1;
                let textura = cena
                    .gltf_materials
                    .get(primitiva.material_index)
                    .is_some_and(|m| m.pbr_metallic_roughness.base_color_texture.is_some());
                if textura {
                    self.primitivas_texturizadas += 1;
                    self.triangulos_texturizados += tris;
                }
            }
            self.triangulos += total;
            por_definicao.insert(recurso.id.as_str(), total);
        }

        let mut contagem = Contagem::default();
        percorrer(&cena.scene_hierarchy, &por_definicao, &mut contagem);
        // A raiz da hierarquia não é instância.
        self.instancias = contagem.nos.saturating_sub(1);
        self.triangulos_expandidos = contagem.triangulos;
    }

    /// Preenche os números da cena do importador: triângulos com UV e chapas com veio.
    pub(crate) fn contar_importador(&mut self, cena: &importador::Cena) {
        for malha in &cena.malhas {
            self.triangulos_importador += malha.triangulos.len() as u64;
            self.triangulos_importador_com_uv +=
                malha.triangulos.iter().filter(|t| t.uvs.is_some()).count() as u64;
        }
        for no in &cena.nos {
            if let Some(candidata) = &no.candidata {
                self.conta_chapa(candidata);
            }
            for corpo in &no.corpos {
                if let Some(candidata) = &corpo.candidata {
                    self.conta_chapa(candidata);
                }
            }
        }
    }

    fn conta_chapa(&mut self, candidata: &Candidata) {
        self.chapas_candidatas += 1;
        if candidata.veio.is_some() {
            self.chapas_com_veio += 1;
        }
    }
}

/// Soma da hierarquia: nós (com a raiz) e triângulos contando cada instância.
#[derive(Default)]
struct Contagem {
    nos: usize,
    triangulos: u64,
}

fn percorrer(no: &InstancedNode, por_definicao: &HashMap<&str, u64>, contagem: &mut Contagem) {
    contagem.nos += 1;
    if let Some(tris) = no
        .mesh_resource_id
        .as_deref()
        .and_then(|id| por_definicao.get(id))
    {
        contagem.triangulos += tris;
    }
    for filho in &no.children {
        percorrer(filho, por_definicao, contagem);
    }
}

/// Avisos da OpenSKP: guarda no máximo [`Avisos::LIMITE`], contando o resto. Os guardados ficam em ordem
/// alfabética e sem repetição, para que o resultado não dependa da ordem em que os avisos chegaram.
#[derive(Debug, Default)]
pub(crate) struct Avisos {
    pub(crate) guardados: Vec<String>,
    pub(crate) omitidos: usize,
}

impl Avisos {
    pub(crate) const LIMITE: usize = 100;

    /// Anota uma mensagem. Mensagem já guardada não conta. Com a lista cheia, a nova entra só se for menor
    /// que a última: a última sai e conta como omitida. Assim os guardados são sempre os `LIMITE` menores.
    pub(crate) fn anotar(&mut self, mensagem: &str) {
        let posicao = match self
            .guardados
            .binary_search_by(|guardado| guardado.as_str().cmp(mensagem))
        {
            Ok(_) => return,
            Err(posicao) => posicao,
        };
        if self.guardados.len() < Self::LIMITE {
            self.guardados.insert(posicao, mensagem.to_string());
        } else if posicao < Self::LIMITE {
            self.guardados.pop();
            self.guardados.insert(posicao, mensagem.to_string());
            self.omitidos += 1;
        } else {
            self.omitidos += 1;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::Avisos;

    /// Cento e cinquenta mensagens distintas, com número de três dígitos (a ordem do texto é a do número).
    fn mensagens() -> Vec<String> {
        (0..150).map(|i| format!("aviso {i:03}")).collect()
    }

    fn anotar_em(ordem: &[String]) -> Avisos {
        let mut avisos = Avisos::default();
        for m in ordem {
            avisos.anotar(m);
        }
        avisos
    }

    #[test]
    fn ordem_de_chegada_diferente_da_o_mesmo_resultado() {
        let crescente = mensagens();
        let decrescente: Vec<String> = crescente.iter().rev().cloned().collect();
        let embaralhada: Vec<String> = (0..150)
            .map(|i| crescente[(i * 37) % 150].clone())
            .collect();
        let a = anotar_em(&crescente);
        let b = anotar_em(&decrescente);
        let c = anotar_em(&embaralhada);
        assert_eq!(a.guardados, b.guardados);
        assert_eq!(a.guardados, c.guardados);
        assert_eq!(a.omitidos, b.omitidos);
        assert_eq!(a.omitidos, c.omitidos);
    }

    #[test]
    fn cento_e_cinquenta_distintas_guardam_cem_e_omitem_cinquenta() {
        let crescente = mensagens();
        let decrescente: Vec<String> = crescente.iter().rev().cloned().collect();
        for ordem in [&crescente, &decrescente] {
            let avisos = anotar_em(ordem);
            assert_eq!(avisos.guardados.len(), 100);
            assert_eq!(avisos.omitidos, 50);
            // Os guardados são os 100 menores, em ordem.
            assert_eq!(avisos.guardados, crescente[..100].to_vec());
        }
    }

    #[test]
    fn mensagem_repetida_nao_conta() {
        let mut avisos = Avisos::default();
        avisos.anotar("x");
        avisos.anotar("x");
        assert_eq!(avisos.guardados, vec!["x".to_string()]);
        assert_eq!(avisos.omitidos, 0);

        // Com a lista cheia, uma repetida de um guardado também não conta.
        let mut cheia = anotar_em(&mensagens());
        let antes = cheia.omitidos;
        cheia.anotar("aviso 000");
        assert_eq!(cheia.omitidos, antes);
        assert_eq!(cheia.guardados.len(), 100);
    }
}
