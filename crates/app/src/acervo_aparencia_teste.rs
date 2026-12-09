//! A aparência do acervo não muda a fabricação: aplicada às peças da cozinha de exemplo, a lista de
//! corte, o plano de corte, os DXF e o CSV de orçamento saem byte a byte iguais (e o plano igual).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use editor::{ModoSelecao, Sessao};
use modelo::{Chapa, Id, Projeto};

use crate::acervo_teste::montar_acervo_de_teste;

/// Pasta temporária única por teste, apagada ao sair.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let caminho = std::env::temp_dir().join(format!(
            "axiordos-aparencia-app-{}-{n}-{nome}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&caminho);
        std::fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        Pasta(caminho)
    }

    fn caminho(&self) -> &Path {
        &self.0
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// As saídas de fabricação do projeto, como o programa as gera para a pessoa.
#[derive(Debug, PartialEq)]
struct Saidas {
    lista_de_corte: Vec<u8>,
    plano: fabricacao::Plano,
    orcamento: Vec<u8>,
    dxf: BTreeMap<String, Vec<u8>>,
}

fn saidas(projeto: &Projeto, perfil: &fabricacao::Perfil) -> Saidas {
    let pecas = fabricacao::pecas_do_projeto(projeto, perfil);
    let ferragens = fabricacao::ferragens_do_projeto(projeto, perfil);
    Saidas {
        lista_de_corte: fabricacao::escrever_lista(projeto, perfil, &pecas, &ferragens),
        plano: fabricacao::planejar(projeto, perfil, &pecas).expect("o plano sai"),
        orcamento: fabricacao::escrever_orcamento(projeto, &pecas, &ferragens),
        dxf: fabricacao::para_testes::gerar_dxf(perfil, &pecas)
            .expect("o DXF sai")
            .arquivos,
    }
}

#[test]
fn aparencia_do_acervo_nas_pecas_nao_muda_a_fabricacao_da_cozinha() {
    let pasta = Pasta::nova("fabricacao");
    let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
    let perfil = fabricacao::perfis_de_fabrica().remove(0);
    let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let antes = saidas(s.projeto(), &perfil);
    assert!(
        !antes.lista_de_corte.is_empty(),
        "a cozinha tem lista de corte"
    );

    // Todas as peças do primeiro móvel (o balcão), com os materiais delas.
    let movel = s
        .projeto()
        .moveis()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("a cozinha tem móvel");
    let chapas: Vec<Id<Chapa>> = s
        .projeto()
        .chapas()
        .iter()
        .filter(|(_, c)| c.movel == movel)
        .map(|(id, _)| id)
        .collect();
    s.selecionar_chapas(movel, &chapas, ModoSelecao::Substituir);
    let feito = s
        .aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .expect("a aparência entra");
    assert!(feito.materiais >= 1 && feito.pecas >= 1);
    let com_textura = s
        .projeto()
        .materiais()
        .iter()
        .filter(|(_, m)| m.textura.is_some())
        .count();
    assert!(com_textura >= 1, "a aparência do acervo entrou no material");

    let depois = saidas(s.projeto(), &perfil);
    assert_eq!(
        antes.lista_de_corte, depois.lista_de_corte,
        "lista de corte"
    );
    assert_eq!(antes.plano, depois.plano, "plano de corte");
    assert_eq!(antes.orcamento, depois.orcamento, "CSV de orçamento");
    assert_eq!(antes.dxf, depois.dxf, "DXF das peças");
}
