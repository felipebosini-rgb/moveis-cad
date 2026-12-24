//! O G-code como saída da exportação: a máquina entra no perfil pelo `.axmaq`, os achados dela vão para a
//! lista da tela e os programas vão para a pasta, junto com a lista e as etiquetas.

mod comum;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use comum::{mm, projeto_com_ferragem, projeto_de_pecas_com_usinagens};
use fabricacao::maquina::{ConfigMaquina, UsoDaFresa};
use fabricacao::maquina_no_perfil::{
    DestinoDaImportacao, ErroAoSalvar, ErroDaImportacao, arquivo_da_maquina, conferir_maquina,
    destino_da_importacao, mudancas_da_troca, perfil_da_maquina, trocar_a_maquina,
};
use fabricacao::perfil::{FerramentaRasgo, MomentoDaUsinagem, NOME_DO_EXEMPLO_DE_CNC, TipoPerfil};
use fabricacao::perfis_da_empresa::CatalogoDePerfis;
use fabricacao::sessao_de_exportacao::{Motivo, SessaoDeExportacao};
use fabricacao::trajetoria::trajetorias_do_projeto;
use fabricacao::{
    ArquivoDeMaquina, ErroExportacao, Exportacao, Nivel, Perfil, Saidas, Verificacao,
    chave_do_aviso, exportar, gcode_do_projeto, ler_arquivo_de_maquina, perfis_de_fabrica,
    verificar_exportacao,
};
use modelo::{Face, OrigemUsinagem, Projeto, Usinagem};

const DATA: &str = "2026-12-22";
const GENERICA: &[u8] = include_bytes!("dados/maquina-generica.axmaq");

fn generica() -> ArquivoDeMaquina {
    ler_arquivo_de_maquina(GENERICA).expect("a máquina genérica é aceita")
}

/// O perfil que sai da importação da máquina genérica.
fn importado() -> Perfil {
    perfil_da_maquina(&generica(), &CatalogoDePerfis::novo(), "Router da oficina")
        .expect("a máquina genérica vira perfil")
}

fn maquina(p: &mut Perfil) -> &mut ConfigMaquina {
    p.maquina.as_mut().expect("o perfil tem máquina")
}

fn furo(face: Face, diametro: f64, escareado: bool) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(50.0),
        y: mm(60.0),
        diametro: mm(diametro),
        profundidade: mm(10.0),
        passante: false,
        escareado,
        origem: OrigemUsinagem::Manual,
    }
}

/// Três peças de 2000 x 1500: uma por chapa. As duas primeiras com furo.
fn tres_chapas(diametro: f64) -> Projeto {
    let furo = |d| vec![furo(Face::Principal, d, false)];
    projeto_de_pecas_com_usinagens(
        vec![furo(diametro), furo(8.0), vec![]],
        2_000.0,
        1_500.0,
        18.0,
    )
}

fn todas_as_ciencias(v: &[Verificacao]) -> BTreeSet<String> {
    v.iter()
        .filter(|v| v.nivel == Nivel::Aviso)
        .map(chave_do_aviso)
        .collect()
}

fn exportar_ciente(projeto: &Projeto, perfil: &Perfil) -> Exportacao {
    let ciencias = todas_as_ciencias(&verificar_exportacao(projeto, perfil));
    exportar(projeto, perfil, DATA, &ciencias).expect("exporta")
}

fn codigos(v: &[Verificacao]) -> Vec<&str> {
    v.iter().map(|v| v.codigo).collect()
}

fn programas(e: &Exportacao) -> Vec<&str> {
    e.arquivos
        .keys()
        .filter(|n| n.starts_with("cnc/") || n.ends_with(".nc"))
        .map(String::as_str)
        .collect()
}

fn resumo(e: &Exportacao) -> String {
    String::from_utf8(e.arquivos["resumo.txt"].clone()).expect("UTF-8")
}

fn pasta_de_teste(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("axiordos-gcode-exp-{}-{nome}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    p
}

// ---------------------------------------------------------------------------------------------
// Do .axmaq à pasta
// ---------------------------------------------------------------------------------------------

#[test]
fn maquina_importada_grava_um_programa_por_chapa_igual_ao_do_gerador() {
    let (projeto, perfil) = (tres_chapas(5.0), importado());
    let raiz = pasta_de_teste("importada");
    let mut s = SessaoDeExportacao::nova(perfil.clone());
    s.verificar(&projeto);
    for linha in s.linhas_para_tela() {
        s.aceitar_chave(&linha.chave);
    }
    let r = s.exportar(&projeto, &raiz, DATA).expect("exporta");
    assert!(r.geradas.gcode && r.geradas.lista && r.geradas.etiquetas && !r.parcial);
    let esperados = gcode_do_projeto(&projeto, &perfil).arquivos;
    assert_eq!(esperados.len(), 3, "uma peça por chapa");
    let mut gravados: Vec<String> = fs::read_dir(r.pasta.join("cnc"))
        .expect("pasta cnc")
        .map(|e| e.expect("arquivo").file_name().into_string().expect("nome"))
        .collect();
    gravados.sort();
    assert_eq!(
        gravados,
        [
            "chapa-01-NAO-VALIDADO.nc",
            "chapa-02-NAO-VALIDADO.nc",
            "chapa-03-NAO-VALIDADO.nc"
        ]
    );
    for (nome, bytes) in &esperados {
        assert!(
            fs::read(r.pasta.join(nome)).expect("lê") == *bytes,
            "{nome}: byte a byte"
        );
    }
    let texto = fs::read_to_string(r.pasta.join("resumo.txt")).expect("resumo");
    let secao = texto
        .split("\n\n")
        .find(|s| s.starts_with("G-code:"))
        .expect("seção do G-code");
    assert!(
        secao.starts_with("G-code: 3 arquivo(s) em cnc/, NÃO VALIDADO"),
        "{secao}"
    );
    assert!(
        secao.contains(
            "- cnc/chapa-01-NAO-VALIDADO.nc: material MDF Branco 18, espessura 18 mm, ferramentas T"
        ),
        "{secao}"
    );
    // As ferramentas de cada chapa: a terceira não tem furo.
    let linha = |n: usize| {
        secao
            .lines()
            .find(|l| l.contains(&format!("chapa-0{n}-")))
            .expect("linha da chapa")
    };
    assert!(linha(1).contains("T3 Broca 5 (5 mm)"), "{secao}");
    assert!(linha(2).contains("T2 Broca 8 (8 mm)"), "{secao}");
    assert!(
        linha(3).ends_with("ferramentas T1 Fresa 6 (6 mm)"),
        "{secao}"
    );
    assert!(secao.contains("parada de emergência"), "{secao}");
    assert!(texto.contains("Avisos aceitos: ") && texto.contains("GC002"));
    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn resumo_diz_onde_cada_gc001_acontece() {
    let mut perfil = importado();
    let gcode = maquina(&mut perfil).gcode.as_mut().expect("dialeto");
    // Um M que o conferidor não conhece (o vácuo) no começo de todo programa.
    gcode.inicio.push("M10".to_owned());
    let e = exportar_ciente(&tres_chapas(5.0), &perfil);
    let texto = resumo(&e);
    let onde = texto
        .split("Onde cada aviso GC001 acontece\n")
        .nth(1)
        .and_then(|t| t.lines().next())
        .expect("a linha do aviso");
    assert!(onde.contains("M10"), "{onde}");
    for chapa in ["chapa 1 (linha ", "chapa 2 (linha ", "chapa 3 (linha "] {
        assert!(onde.contains(chapa), "{onde}");
    }
}

#[test]
fn com_gcode_desligado_resumo_e_arquivos_nao_mudam_um_byte() {
    // Ter a máquina no perfil não muda nada enquanto o G-code está desligado: só o SHA-256 do perfil.
    let projeto = tres_chapas(5.0);
    let mut desligado = importado();
    desligado.identificacao.saidas.gcode = false;
    let e = exportar_ciente(&projeto, &desligado);
    assert!(programas(&e).is_empty() && !e.geradas.gcode);
    assert!(!resumo(&e).contains("G-code"), "{}", resumo(&e));
    let ligado = exportar_ciente(&projeto, &importado());
    for (nome, bytes) in e.arquivos.iter().filter(|(n, _)| *n != "resumo.txt") {
        assert!(ligado.arquivos.get(nome) == Some(bytes), "{nome}");
    }
}

// ---------------------------------------------------------------------------------------------
// O que segura o G-code, e só ele
// ---------------------------------------------------------------------------------------------

#[test]
fn ferragem_nao_conferida_segura_o_gcode_e_deixa_sair_lista_e_orcamento() {
    let e = exportar_ciente(&projeto_com_ferragem(false), &importado());
    assert!(codigos(&e.verificacoes).contains(&"FB009"));
    assert!(programas(&e).is_empty() && !e.geradas.gcode && !e.geradas.dxf);
    assert!(e.geradas.lista && e.geradas.orcamento);
    assert!(e.arquivos.contains_key("lista.csv") && e.arquivos.contains_key("orcamento.csv"));
    let texto = resumo(&e);
    assert!(
        texto.contains("G-code: não gerado\n- por causa de FB009"),
        "{texto}"
    );
    assert!(!texto.contains("parada de emergência"), "{texto}");
    // A linha das saídas bloqueadas cita o G-code pelo nome.
    let bloqueadas = texto
        .lines()
        .find_map(|l| l.strip_prefix("Saídas bloqueadas: "))
        .expect("a linha das saídas bloqueadas");
    let nomes: Vec<&str> = bloqueadas.split(", ").collect();
    assert!(nomes.contains(&"G-code"), "{bloqueadas}");
    assert!(!nomes.contains(&"lista"), "{bloqueadas}");
    // Só com o G-code ligado, não sobra nada para sair.
    let mut so_gcode = importado();
    let s = &mut so_gcode.identificacao.saidas;
    (s.lista, s.orcamento, s.etiquetas, s.dxf, s.plano) = (false, false, false, false, false);
    let projeto = projeto_com_ferragem(false);
    let ciencias = todas_as_ciencias(&verificar_exportacao(&projeto, &so_gcode));
    assert!(matches!(
        exportar(&projeto, &so_gcode, DATA, &ciencias),
        Err(ErroExportacao::Bloqueada { .. })
    ));
}

#[test]
fn fb020_numa_peca_segura_todas_as_chapas_e_a_exportacao_e_parcial() {
    // Furo de 3 mm: nenhuma broca de 3 nem fresa que caiba. Só a primeira chapa tem o problema.
    let (projeto, perfil) = (tres_chapas(3.0), importado());
    let t = trajetorias_do_projeto(&projeto, &perfil);
    let fb020: Vec<_> = t
        .verificacoes
        .iter()
        .filter(|v| v.codigo == "FB020")
        .collect();
    assert_eq!(fb020.len(), 1, "{:?}", t.verificacoes);
    assert_eq!(fb020[0].bloqueia, Saidas::SO_GCODE);
    assert_eq!(t.plano.expect("plano").chapas.len(), 3);
    assert!(t.chapas.is_empty(), "um erro limpa a trajetória de todas");

    let raiz = pasta_de_teste("fb020");
    let mut s = SessaoDeExportacao::nova(perfil);
    s.verificar(&projeto);
    s.aceitar_todos();
    // Sem programa, não há do que dar ciência um a um: o "ciência a todos" basta.
    let lib = s.pode_exportar(&projeto).expect("sai o resto");
    assert!(lib.parcial && !lib.saidas.gcode && lib.saidas.lista && lib.saidas.dxf);
    let m = lib.mensagem.expect("mensagem");
    assert!(m.contains("parcial") && m.contains("G-code"), "{m}");
    let r = s.exportar(&projeto, &raiz, DATA).expect("exporta");
    assert!(r.parcial && !r.geradas.gcode && r.geradas.lista);
    assert!(r.pasta.join("lista.csv").exists() && !r.pasta.join("cnc").exists());
    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn erro_que_segura_o_gcode_tira_os_avisos_que_so_interessam_a_ele() {
    let pecas = |diametro| {
        projeto_de_pecas_com_usinagens(
            vec![
                vec![furo(Face::Principal, 8.0, true)],
                vec![furo(Face::Principal, diametro, false)],
            ],
            200.0,
            150.0,
            18.0,
        )
    };
    let mut perfil = importado();
    let m = maquina(&mut perfil);
    m.corte.as_mut().expect("corte").area_da_peca_pequena = 1_000;
    m.gcode.as_mut().expect("g").inicio.push("M10".to_owned());
    let so_do_gcode = ["FB022", "FB024", "GC001", "GC002"];
    let bom = verificar_exportacao(&pecas(8.0), &perfil);
    for c in so_do_gcode {
        assert!(codigos(&bom).contains(&c), "{c}: {bom:?}");
    }
    let ruim = verificar_exportacao(&pecas(3.0), &perfil);
    assert!(codigos(&ruim).contains(&"FB020"), "{ruim:?}");
    for c in so_do_gcode {
        assert!(!codigos(&ruim).contains(&c), "{c}: {ruim:?}");
    }
}

#[test]
fn fb022_e_fb024_apontam_a_peca() {
    let projeto = projeto_de_pecas_com_usinagens(
        vec![vec![furo(Face::Principal, 8.0, true)], vec![]],
        200.0,
        150.0,
        18.0,
    );
    let mut perfil = importado();
    let corte = maquina(&mut perfil).corte.as_mut().expect("corte");
    corte.area_da_peca_pequena = 1_000;
    let v = verificar_exportacao(&projeto, &perfil);
    let dos =
        |codigo: &str| -> Vec<&Verificacao> { v.iter().filter(|v| v.codigo == codigo).collect() };
    let (fb022, fb024) = (dos("FB022"), dos("FB024"));
    assert_eq!((fb022.len(), fb024.len()), (2, 1), "{v:?}");
    for v in fb022.iter().chain(&fb024) {
        let chapa = projeto
            .chapas()
            .obter(v.chapa.expect("chapa"))
            .expect("existe");
        assert_eq!(v.movel, Some(chapa.movel));
        let numero = v.numero_peca.as_deref().expect("número");
        assert!(v.mensagem.contains(numero), "{v:?}");
    }
    assert_ne!(chave_do_aviso(fb022[0]), chave_do_aviso(fb022[1]));
}

#[test]
fn nada_repetido_na_lista_com_o_gcode_ligado() {
    let verso = vec![
        furo(Face::Verso, 8.0, false),
        furo(Face::Principal, 8.0, true),
    ];
    let projetos = [
        tres_chapas(5.0),
        projeto_com_ferragem(false),
        comum::exemplo().projeto,
        projeto_de_pecas_com_usinagens(vec![verso, vec![]], 200.0, 150.0, 18.0),
    ];
    for projeto in &projetos {
        let com = importado();
        let mut sem = com.clone();
        sem.identificacao.saidas.gcode = false;
        // A conferência do DXF por chapa é a mesma do G-code.
        sem.identificacao.saidas.chapas = true;
        let antes = verificar_exportacao(projeto, &sem);
        let depois = verificar_exportacao(projeto, &com);
        let chaves = |v: &[Verificacao]| -> Vec<String> { v.iter().map(chave_do_aviso).collect() };
        let da_maquina = |v: &Verificacao| {
            ["FB020", "FB021", "FB022", "FB023", "FB024"].contains(&v.codigo)
                || ["PF", "IN", "GC"].iter().any(|p| v.codigo.starts_with(p))
        };
        let base: Vec<Verificacao> = depois.iter().filter(|v| !da_maquina(v)).cloned().collect();
        assert_eq!(chaves(&base), chaves(&antes), "a base, na ordem de sempre");
        for (i, v) in depois.iter().enumerate() {
            assert!(!depois[..i].contains(v), "repetido: {v:?}");
        }
        let ordem = |v: &Verificacao| (v.nivel, v.codigo, v.numero_peca.clone());
        assert!(depois.windows(2).all(|w| ordem(&w[0]) <= ordem(&w[1])));
    }
}

#[test]
fn perfil_invalido_com_gcode_ligado_confere_o_resto_e_nao_exporta() {
    let mut perfil = importado();
    perfil.plano.nesting = None;
    let projeto = tres_chapas(5.0);
    let v = verificar_exportacao(&projeto, &perfil);
    assert!(!codigos(&v).contains(&"PF001"), "{v:?}");
    assert!(matches!(
        exportar(&projeto, &perfil, DATA, &BTreeSet::new()),
        Err(ErroExportacao::PerfilInvalido(_))
    ));
}

#[test]
fn projeto_sem_peca_nao_diz_que_saiu_gcode() {
    let e = exportar_ciente(&Projeto::novo("Vazio"), &importado());
    assert!(programas(&e).is_empty() && !e.geradas.gcode);
    assert!(resumo(&e).contains("G-code: não gerado\n- o projeto não tem chapa"));
}

// ---------------------------------------------------------------------------------------------
// Ciência
// ---------------------------------------------------------------------------------------------

#[test]
fn ciencia_a_todos_deixa_os_avisos_do_gcode_para_um_a_um() {
    let projeto = tres_chapas(5.0);
    let mut perfil = importado();
    let gcode = maquina(&mut perfil).gcode.as_mut().expect("dialeto");
    gcode.inicio.push("M10".to_owned());
    perfil.identificacao.sistema_codigo_externo = Some("fornecedor".to_owned());
    let mut s = SessaoDeExportacao::nova(perfil);
    s.verificar(&projeto);
    assert!(s.avisos_pendentes() > 2, "há avisos comuns também");
    assert_eq!(s.aceitar_todos(), 2);
    assert_eq!((s.avisos_pendentes(), s.pendentes_um_a_um()), (2, 2));
    assert_eq!(s.pode_exportar(&projeto), Err(Motivo::AvisosPendentes(2)));
    let raiz = pasta_de_teste("ciencia");
    assert!(s.exportar(&projeto, &raiz, DATA).is_err());
    assert!(!raiz.exists(), "nada gravado sem a ciência do GC002");
    let pendentes: Vec<_> = s
        .linhas_para_tela()
        .into_iter()
        .filter(|l| l.pede_ciencia && !l.aceito)
        .collect();
    assert_eq!(
        pendentes.iter().map(|l| l.codigo).collect::<Vec<_>>(),
        ["GC001", "GC002"]
    );
    assert!(s.aceitar_chave(&pendentes[0].chave));
    assert_eq!(s.pode_exportar(&projeto), Err(Motivo::AvisosPendentes(1)));
    assert!(s.aceitar_chave(&pendentes[1].chave));
    assert!(s.pode_exportar(&projeto).expect("libera").saidas.gcode);
}

// ---------------------------------------------------------------------------------------------
// Máquina de exemplo
// ---------------------------------------------------------------------------------------------

fn de_exemplo() -> Perfil {
    let p = perfis_de_fabrica()
        .into_iter()
        .find(|p| p.identificacao.nome == NOME_DO_EXEMPLO_DE_CNC)
        .expect("o de exemplo de CNC");
    assert_eq!(p.identificacao.nome, NOME_DO_EXEMPLO_DE_CNC);
    p
}

/// Exporta com toda ciência dada: sai a lista, e nenhum programa.
fn nunca_grava(perfil: &Perfil) {
    let projeto = tres_chapas(5.0);
    let saida = gcode_do_projeto(&projeto, perfil);
    assert!(saida.arquivos.is_empty() && saida.programas.is_empty());
    let pf005: Vec<_> = saida
        .verificacoes
        .iter()
        .filter(|v| v.codigo == "PF005")
        .collect();
    assert_eq!(pf005.len(), 1, "{:?}", saida.verificacoes);
    assert_eq!(
        (pf005[0].nivel, pf005[0].bloqueia),
        (Nivel::Erro, Saidas::SO_GCODE)
    );
    let e = exportar_ciente(&projeto, perfil);
    assert!(programas(&e).is_empty() && !e.geradas.gcode && e.geradas.lista);
    assert!(resumo(&e).contains("- por causa de PF005"));
}

#[test]
fn exemplo_de_fabrica_mostra_a_trajetoria_e_nunca_grava() {
    let exemplo = de_exemplo();
    nunca_grava(&exemplo);
    // A trajetória sai (é para ver), sem erro nenhum.
    let t = trajetorias_do_projeto(&tres_chapas(5.0), &exemplo);
    assert_eq!(t.chapas.len(), 3, "{:?}", t.verificacoes);
    // Os achados dela continuam na lista, junto do PF005.
    let ruim = gcode_do_projeto(&tres_chapas(2.0), &exemplo).verificacoes;
    assert!(codigos(&ruim).contains(&"FB020") && codigos(&ruim).contains(&"PF005"));
}

#[test]
fn exemplo_salvo_importado_duplicado_ou_trocado_continua_sem_gravar() {
    let texto = arquivo_da_maquina(&de_exemplo()).expect("salva em arquivo");
    let arquivo = ler_arquivo_de_maquina(texto.as_bytes()).expect("lê de volta");
    assert!(arquivo.maquina.de_exemplo);
    let mut catalogo = CatalogoDePerfis::novo();
    // Importado, com o nome que está no arquivo.
    let novo = perfil_da_maquina(&arquivo, &catalogo, &arquivo.nome).expect("importa");
    nunca_grava(&novo);
    // Duplicado.
    let copia = catalogo
        .duplicar(NOME_DO_EXEMPLO_DE_CNC, "Minha CNC")
        .expect("duplica");
    nunca_grava(&copia);
    // Posto no lugar de uma máquina de verdade.
    catalogo.salvar(importado()).expect("salva");
    let trocado = trocar_a_maquina(&arquivo, &catalogo, "Router da oficina").expect("troca");
    nunca_grava(&trocado);
    // Só sai quando alguém a tira do arquivo.
    let editado = texto.replace(",\n    \"de_exemplo\": true", "");
    assert_ne!(editado, texto);
    let arquivo = ler_arquivo_de_maquina(editado.as_bytes()).expect("lê o editado");
    let perfil = perfil_da_maquina(&arquivo, &catalogo, "CNC preenchida").expect("importa");
    assert_eq!(
        programas(&exportar_ciente(&tres_chapas(5.0), &perfil)).len(),
        3
    );
}

// ---------------------------------------------------------------------------------------------
// Importar e salvar
// ---------------------------------------------------------------------------------------------

#[test]
fn importar_cria_o_perfil_ligado_para_cnc_com_a_ficha() {
    let arquivo = generica();
    let p = importado();
    assert_eq!(p.identificacao.nome, "Router da oficina");
    assert_eq!(p.identificacao.tipo, TipoPerfil::Maquina);
    assert!(p.identificacao.saidas.gcode && p.identificacao.saidas.lista);
    let nesting = p.plano.nesting.expect("arranjo livre");
    assert_eq!(nesting.diametro_da_fresa, None);
    assert_eq!(p.usinagem.momento, MomentoDaUsinagem::AntesDaFita);
    assert_eq!(p.usinagem.rasgo, FerramentaRasgo::Fresa);
    assert!(p.usinagem.faces_usinadas.contains(&Face::Principal));
    assert_eq!(p.maquina.as_ref(), Some(&arquivo.maquina));
    assert_eq!(p.validar(), vec![]);
    let ficha = p.ficha_da_maquina.as_ref().expect("ficha");
    assert_eq!(ficha.nome, "Máquina genérica");
    assert_eq!(ficha.observacoes, arquivo.observacoes);
    assert_eq!(ficha.exemplo_de_saida, arquivo.exemplo_de_saida);
    assert!(ficha.exemplo_de_saida.is_some());
    // E salvar devolve o arquivo inteiro.
    assert_eq!(arquivo_da_maquina(&p), Ok(arquivo.para_json()));
}

#[test]
fn salvar_devolve_a_ficha_toda_e_nunca_inventa_o_exemplo() {
    let mut arquivo = generica();
    arquivo.fabricante = Some("Fabricante".to_owned());
    arquivo.modelo = Some("M-1".to_owned());
    arquivo.comando = Some("Comando".to_owned());
    arquivo.exemplo_de_saida = None;
    let c = CatalogoDePerfis::novo();
    let mut p = perfil_da_maquina(&arquivo, &c, "Outro nome").expect("importa");
    let texto = arquivo_da_maquina(&p).expect("salva");
    assert_eq!(texto, arquivo.para_json());
    assert!(!texto.contains("exemplo_de_saida"));
    // Sem ficha, o nome é o do perfil.
    p.ficha_da_maquina = None;
    let lido = ler_arquivo_de_maquina(arquivo_da_maquina(&p).expect("salva").as_bytes());
    assert_eq!(lido.expect("lê").nome, "Outro nome");
    // Sem máquina, ou com um cadastro que o arquivo não aceita, não sai nada.
    maquina(&mut p).corte = None;
    assert!(matches!(
        arquivo_da_maquina(&p),
        Err(ErroAoSalvar::NaoSeriaAceito(_))
    ));
    p.maquina = None;
    assert_eq!(arquivo_da_maquina(&p), Err(ErroAoSalvar::SemMaquina));
}

#[test]
fn o_nome_decide_entre_criar_trocar_e_recusar() {
    let arquivo = generica();
    let mut c = CatalogoDePerfis::novo();
    let fabrica = c.fabrica()[2].identificacao.nome.clone();
    c.duplicar(&fabrica, "Serraria").expect("duplica");
    assert_eq!(
        destino_da_importacao(&c, "Router"),
        Ok(DestinoDaImportacao::PerfilNovo)
    );
    assert_eq!(
        destino_da_importacao(&c, " SERRARIA "),
        Ok(DestinoDaImportacao::TrocaDeMaquina)
    );
    assert!(matches!(
        destino_da_importacao(&c, &fabrica.to_uppercase()),
        Err(ErroDaImportacao::NomeDeFabrica(_))
    ));
    assert_eq!(
        destino_da_importacao(&c, "  "),
        Err(ErroDaImportacao::NomeVazio)
    );
    // Cada função só faz o seu caso.
    assert_eq!(
        perfil_da_maquina(&arquivo, &c, "serraria"),
        Err(ErroDaImportacao::NomeDaEmpresa("serraria".to_owned()))
    );
    assert_eq!(
        trocar_a_maquina(&arquivo, &c, "Router"),
        Err(ErroDaImportacao::SemPerfil("Router".to_owned()))
    );
    for r in [
        perfil_da_maquina(&arquivo, &c, &fabrica),
        trocar_a_maquina(&arquivo, &c, &fabrica),
    ] {
        assert!(
            matches!(r, Err(ErroDaImportacao::NomeDeFabrica(_))),
            "{r:?}"
        );
    }
}

#[test]
fn trocar_a_maquina_preserva_o_resto_do_perfil() {
    let arquivo = generica();
    let mut c = CatalogoDePerfis::novo();
    let mut antes = importado();
    antes.identificacao.saidas.orcamento = false;
    antes.identificacao.saidas.gcode = false;
    antes.medidas.casas_decimais = 2;
    antes.usinagem.brocas = vec![mm(5.0), mm(8.0)];
    antes.usinagem.momento = MomentoDaUsinagem::DepoisDaFita;
    antes.usinagem.rasgo = FerramentaRasgo::Serra;
    antes.plano.nesting = None;
    antes.maquina = None;
    antes.ficha_da_maquina = None;
    c.salvar(antes.clone()).expect("salva");
    let depois = trocar_a_maquina(&arquivo, &c, "router da oficina").expect("troca");
    assert_eq!(depois.validar(), vec![]);
    // Fora o que a CNC precisa, a máquina e a ficha, é o perfil de antes.
    let mut esperado = antes;
    let ligado = importado();
    esperado.identificacao.saidas.gcode = true;
    esperado.usinagem.momento = MomentoDaUsinagem::AntesDaFita;
    esperado.usinagem.rasgo = FerramentaRasgo::Fresa;
    esperado.plano.nesting = ligado.plano.nesting;
    esperado.maquina = ligado.maquina;
    esperado.ficha_da_maquina = ligado.ficha_da_maquina;
    assert_eq!(depois, esperado);
}

/// Troca a máquina de `antes` pela genérica (contorno de 6 mm) e devolve o perfil e a lista do que muda.
fn trocado(mut antes: Perfil) -> (Perfil, Vec<String>) {
    antes.identificacao.nome = "Serraria".into();
    let mut c = CatalogoDePerfis::novo();
    let antes = c.salvar(antes).expect("o perfil de antes é válido");
    let depois = trocar_a_maquina(&generica(), &c, "Serraria").expect("troca");
    let mudancas = mudancas_da_troca(&antes, &depois);
    // Desfeito o que a lista diz (e a máquina, a ficha e o tipo), sobra o perfil de antes: um ajuste novo
    // da CNC que a lista não conte cai aqui.
    let mut desfeito = depois.clone();
    desfeito.maquina = antes.maquina.clone();
    desfeito.ficha_da_maquina = antes.ficha_da_maquina.clone();
    desfeito.identificacao.tipo = antes.identificacao.tipo;
    let citada = |trecho: &str| mudancas.iter().any(|m| m.contains(trecho));
    if citada("plano de corte") || antes.fresa_do_nesting() == depois.fresa_do_nesting() {
        desfeito.plano.nesting = antes.plano.nesting;
    }
    if citada("antes da fita") {
        desfeito.usinagem.momento = antes.usinagem.momento;
    }
    if citada("rasgo") {
        desfeito.usinagem.rasgo = antes.usinagem.rasgo;
    }
    if citada("face principal") {
        desfeito.usinagem.faces_usinadas = antes.usinagem.faces_usinadas.clone();
    }
    if citada("G-code") {
        desfeito.identificacao.saidas.gcode = antes.identificacao.saidas.gcode;
    }
    assert_eq!(
        desfeito, antes,
        "mudou algo que a lista não diz: {mudancas:?}"
    );
    (depois, mudancas)
}

#[test]
fn a_lista_da_troca_diz_tudo_o_que_muda_num_perfil_de_serra() {
    let mut p = perfis_de_fabrica().remove(2);
    p.identificacao.saidas.dxf = true;
    p.usinagem.momento = MomentoDaUsinagem::DepoisDaFita;
    p.usinagem.rasgo = FerramentaRasgo::Serra;
    p.usinagem.faces_usinadas = vec![Face::Verso];
    assert_eq!(
        trocado(p.clone()).1,
        [
            "O plano de corte passa de serra para arranjo com fresa de 6 mm",
            "A furação passa a ser antes da fita: os DXF por peça mudam",
            "O rasgo passa de serra para fresa, também nos DXF por peça",
            "A face principal das peças passa a ser usinada",
            "A saída de G-code passa a ficar ligada",
        ]
    );
    // Sem a saída de DXF por peça, a lista não fala dela.
    p.identificacao.saidas.dxf = false;
    let mudancas = trocado(p).1;
    assert_eq!(mudancas.len(), 5);
    assert!(mudancas.iter().all(|m| !m.contains("DXF")), "{mudancas:?}");
}

#[test]
fn a_lista_da_troca_so_diz_o_que_muda_naquele_perfil() {
    // Cópia do "Fornecedor padrão": já é antes da fita, com fresa e na face principal.
    assert_eq!(
        trocado(perfis_de_fabrica().remove(2)).1,
        [
            "O plano de corte passa de serra para arranjo com fresa de 6 mm",
            "A saída de G-code passa a ficar ligada",
        ]
    );
    // Já importado antes: nada muda além da máquina.
    assert!(trocado(importado()).1.is_empty());
    // O diâmetro fixo igual ao da fresa nova sai do cadastro sem mudar o plano.
    let mut fixo = importado();
    fixo.plano
        .nesting
        .as_mut()
        .expect("arranjo")
        .diametro_da_fresa = Some(mm(6.0));
    assert!(trocado(fixo.clone()).1.is_empty());
    // Diferente, muda o espaço entre as peças. A máquina de antes não tinha cadastro.
    fixo.maquina = None;
    fixo.ficha_da_maquina = None;
    fixo.identificacao.saidas.gcode = false;
    fixo.plano
        .nesting
        .as_mut()
        .expect("arranjo")
        .diametro_da_fresa = Some(mm(9.5));
    let (depois, mudancas) = trocado(fixo);
    assert_eq!(
        mudancas,
        [
            "A fresa do plano de corte passa de 9,5 mm para 6 mm",
            "A saída de G-code passa a ficar ligada",
        ]
    );
    assert_eq!(depois.fresa_do_nesting(), Some(mm(6.0)));
    // A fresa de contorno da máquina velha também conta.
    let mut velha = importado();
    for f in &mut maquina(&mut velha).ferramentas {
        if f.usos == [UsoDaFresa::Contorno] {
            f.diametro = mm(10.0);
        }
    }
    assert_eq!(
        trocado(velha).1,
        ["A fresa do plano de corte passa de 10 mm para 6 mm"]
    );
}

#[test]
fn furadeira_sem_fresa_de_contorno_e_recusada_com_o_motivo() {
    let mut arquivo = generica();
    for f in &mut arquivo.maquina.ferramentas {
        f.usos.retain(|u| *u != UsoDaFresa::Contorno);
    }
    arquivo.maquina.ferramentas.remove(0);
    let c = CatalogoDePerfis::novo();
    let erro = perfil_da_maquina(&arquivo, &c, "Furadeira").expect_err("recusada");
    assert_eq!(erro, ErroDaImportacao::SemFresaDeContorno);
    assert_eq!(conferir_maquina(&arquivo), Err(erro.clone()));
    assert!(erro.to_string().contains("fresa de contorno"), "{erro}");
}

#[test]
fn o_perfil_da_importacao_passa_sempre_pela_validacao() {
    // Um cadastro que não veio da leitura do arquivo não escapa da validação do perfil.
    let mut arquivo = generica();
    arquivo.maquina.mesa.tamanho_x = mm(0.0);
    let c = CatalogoDePerfis::novo();
    assert!(matches!(
        perfil_da_maquina(&arquivo, &c, "Ruim"),
        Err(ErroDaImportacao::Invalido(_))
    ));
}
