//! A planta do primeiro nível como SVG, pelo mesmo gerador que a tela Planta do desktop usa
//! (`cad2d`). Sem web_sys: a tela só mostra o texto e o contêiner.

use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta, para_svg};
use modelo::{Id, Nivel, Projeto};

/// A escala de impressão da planta na tela (1:50, o padrão do programa).
const ESCALA: f64 = 50.0;

/// Por que não há planta para mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SemPlanta {
    /// O projeto não tem paredes no nível que a tela mostra.
    SemParedes,
}

impl SemPlanta {
    /// A mensagem que a tela mostra.
    pub fn mensagem(&self) -> &'static str {
        match self {
            SemPlanta::SemParedes => "Este projeto não tem planta.",
        }
    }
}

/// Nome que a tela mostra para os ambientes que não estão em nível nenhum.
pub const SEM_NIVEL: &str = "Sem nível";

/// A planta pronta: o SVG, quantas formas de desenho ele tem (para conferir que não saiu vazio)
/// e o nome do nível que ela mostra, para a pessoa saber qual planta está vendo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlantaSvg {
    pub svg: String,
    pub formas: usize,
    pub nivel: String,
}

/// Gera a planta do primeiro nível com paredes, na ordem que o usuário vê (`ordem` do nível e,
/// no empate, a cota). Os ambientes sem nível entram por último, como candidatos: um projeto
/// sem níveis, ou cujas paredes estão todas sem nível, mostra essa planta. Assim o exemplo, cujo
/// subsolo (o de cota mais baixa) está vazio, mostra o térreo.
pub fn gerar(projeto: &Projeto) -> Result<PlantaSvg, SemPlanta> {
    let mut niveis: Vec<(Id<Nivel>, &Nivel)> = projeto.niveis().iter().collect();
    niveis.sort_by(|(_, a), (_, b)| {
        a.ordem
            .cmp(&b.ordem)
            .then(a.elevacao.total_cmp(&b.elevacao))
    });
    let mut candidatos: Vec<(Option<Id<Nivel>>, &str)> = niveis
        .iter()
        .map(|(id, nivel)| (Some(*id), nivel.nome.as_str()))
        .collect();
    candidatos.push((None, SEM_NIVEL));
    for (nivel, nome) in candidatos {
        let mut vista = gerar_planta(projeto, Escopo::Nivel(nivel), &ParametrosVista::default());
        if vista.paredes > 0 {
            let svg = para_svg(&mut vista.documento, ESCALA);
            let formas = contar_formas(&svg);
            return Ok(PlantaSvg {
                svg,
                formas,
                nivel: nome.to_owned(),
            });
        }
    }
    Err(SemPlanta::SemParedes)
}

/// O SVG como `data:` para um `<img>`. Assim o desenho não vira HTML da página: o navegador
/// não roda script nem evento de dentro da imagem, mesmo que um nome no arquivo traga marcação.
pub fn url_do_svg(svg: &str) -> String {
    let mut url = String::from("data:image/svg+xml;charset=utf-8,");
    for byte in svg.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// Quantas formas de desenho há no SVG (linhas, arcos, textos e caminhos), sem o fundo nem a
/// moldura. Serve para o teste de fumaça: uma planta com paredes tem muitas.
pub fn contar_formas(svg: &str) -> usize {
    ["<line ", "<circle ", "<path ", "<text "]
        .iter()
        .map(|marca| svg.matches(marca).count())
        .sum()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn projeto_sem_paredes_nao_tem_planta() {
        let projeto = Projeto::novo("Vazio");
        assert_eq!(gerar(&projeto), Err(SemPlanta::SemParedes));
        assert_eq!(
            SemPlanta::SemParedes.mensagem(),
            "Este projeto não tem planta."
        );
    }

    #[test]
    fn conta_so_as_formas_do_desenho() {
        let svg = "<svg><rect x=\"0\"/><line x1=\"0\"/><path d=\"M\"/><text x=\"0\">a</text><circle cx=\"0\"/></svg>";
        assert_eq!(contar_formas(svg), 4);
        assert_eq!(contar_formas(""), 0);
    }

    #[test]
    fn url_do_svg_escapa_tudo_que_nao_e_seguro() {
        let url = url_do_svg("<svg a=\"1\">é</svg>");
        assert!(url.starts_with("data:image/svg+xml;charset=utf-8,"));
        assert!(!url["data:image/svg+xml;charset=utf-8,".len()..].contains(['<', '>', '"', ' ']));
        assert!(url.contains("%3Csvg%20a%3D%221%22%3E"));
    }

    #[test]
    fn projeto_do_arquivo_de_exemplo_tem_planta_com_formas() {
        let bytes = include_bytes!("../../arquivo/tests/dados/exemplo-v22.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let aberto =
            crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio)).expect("o exemplo abre");
        let planta = gerar(&aberto.projeto).expect("o exemplo tem paredes");
        assert!(planta.svg.starts_with("<svg"));
        assert!(planta.formas > 0);
        // O nome mostrado é o de um nível do projeto (aqui, o térreo, que tem as paredes).
        assert!(
            aberto
                .projeto
                .niveis()
                .iter()
                .any(|(_, nivel)| nivel.nome == planta.nivel),
            "nível mostrado: {}",
            planta.nivel
        );
        assert_ne!(planta.nivel, SEM_NIVEL);
    }
}
