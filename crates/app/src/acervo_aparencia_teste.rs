//! A aparência do acervo não muda a fabricação: num balcão do catálogo com as ferragens conferidas, a
//! exportação inteira de cada perfil de fábrica (lista, plano, DXF, etiquetas, orçamento e resumo) sai
//! byte a byte igual antes e depois de aplicar a aparência do acervo às peças. (A cozinha de exemplo
//! não serve: a exportação de produção dela é bloqueada, CH020.)

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use catalogo::CatalogoDaEmpresa;
use editor::{ModoSelecao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, Conferencia, Id, ItemFerragem, Material, Medida, Movel, Projeto, RegraFuracao,
    TipoMaterial,
};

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

/// Os arquivos que a exportação de produção gera para um perfil, pelo nome.
fn exportar_com(projeto: &Projeto, perfil: &fabricacao::Perfil) -> BTreeMap<String, Vec<u8>> {
    let aceitos: BTreeSet<String> = fabricacao::verificar_exportacao(projeto, perfil)
        .iter()
        .filter(|v| v.nivel == fabricacao::Nivel::Aviso)
        .map(fabricacao::chave_do_aviso)
        .collect();
    fabricacao::exportar(projeto, perfil, "2026-12-10", &aceitos)
        .expect("a exportação de produção sai")
        .arquivos
}

#[test]
fn aparencia_do_acervo_nas_pecas_nao_muda_a_exportacao_em_nenhum_perfil() {
    let pasta = Pasta::nova("fabricacao");
    let acervo = montar_acervo_de_teste(&pasta.caminho().join("acervo"));
    let (mut s, m) = balcao_do_catalogo();
    let perfis = fabricacao::perfis_de_fabrica();
    let antes: Vec<_> = perfis
        .iter()
        .map(|p| exportar_com(s.projeto(), p))
        .collect();
    assert!(
        antes.iter().all(|arquivos| !arquivos.is_empty()),
        "cada perfil de fábrica sai com arquivos"
    );

    let chapas: Vec<Id<Chapa>> = s
        .projeto()
        .chapas()
        .iter()
        .filter(|(_, c)| c.movel == m)
        .map(|(id, _)| id)
        .collect();
    s.selecionar_chapas(m, &chapas, ModoSelecao::Substituir);
    let feito = s
        .aplicar_acervo_nas_selecionadas(&acervo, "ambientcg/Wood049")
        .expect("a aparência entra");
    assert_eq!(
        feito.materiais, 3,
        "caixa, fundo e frente mudam de aparência"
    );

    for (i, perfil) in perfis.iter().enumerate() {
        let depois = exportar_com(s.projeto(), perfil);
        assert_eq!(
            antes[i].keys().collect::<Vec<_>>(),
            depois.keys().collect::<Vec<_>>(),
            "perfil {i}: os mesmos arquivos"
        );
        for (nome, bytes) in &antes[i] {
            assert!(depois.get(nome) == Some(bytes), "perfil {i}: {nome} mudou");
        }
    }
}

/// As marcas do Revit são etiquetas: nem no ambiente, nem no próprio móvel, mudam um byte da fabricação.
#[test]
fn marcas_do_revit_nao_mudam_a_exportacao_em_nenhum_perfil() {
    let (mut s, m) = balcao_do_catalogo();
    let perfis = fabricacao::perfis_de_fabrica();
    let exportar = |s: &Sessao| -> Vec<_> {
        perfis
            .iter()
            .map(|p| exportar_com(s.projeto(), p))
            .collect()
    };
    let antes = exportar(&s);
    s.aplicar_no_projeto(|projeto| {
        projeto.transacao("marcar", |tx| {
            let marcas = [
                modelo::ETIQUETA_VEIO_DO_REVIT,
                modelo::MotivoAConferir::FormaEmCaixa.etiqueta(),
            ]
            .map(|nome| tx.etiqueta_de_nome(nome, [120; 3]));
            tx.alterar(m, |m| m.etiquetas.extend(marcas))?;
            let ambiente = tx.obter(m).expect("o móvel").ambiente;
            tx.alterar(ambiente, |a| a.etiquetas.extend(marcas))
        })
    })
    .expect("marca");
    assert_eq!(s.total_a_conferir(), 2);
    assert!(exportar(&s) == antes, "a exportação mudou");
}

// ---------------------------------------------------------------- catálogo e balcão de teste

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

/// Um item de ferragem já conferido (a exportação de produção não bloqueia por ferragem sem conferir).
fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: Some(Conferencia {
            data: "2026-12-10".into(),
            por: "teste".into(),
        }),
        forma: Default::default(),
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido() -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// Uma sessão com um balcão inserido do catálogo, e o id do balcão.
fn balcao_do_catalogo() -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(), &c)
        .expect("o balcão entra");
    (s, m)
}
