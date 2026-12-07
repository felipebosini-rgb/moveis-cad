//! Importar o carimbo da empresa de um DXF (etapa 6D, parte B1 a B4 e B6): blocos nomeados,
//! arquivo de WBLOCK, unidades, dependências, casamento das etiquetas, reescrita das etiquetas ao
//! aplicar e os casos hostis. Os DXF são montados à mão, em texto, como o AutoCAD os grava.

use cad2d::dxf::{ErroDxf, gravar_dxf};
use cad2d::prancha::*;
use modelo::{
    Bloco, CampoAutomatico, DefinicaoAtributo, Entidade2D, Forma2D, Insercao, Linha, Texto, Vetor3D,
};

// ---------------------------------------------------------------------------------------
// Montagem do DXF de teste
// ---------------------------------------------------------------------------------------

fn par(c: i32, v: impl std::fmt::Display) -> String {
    format!("{c}\r\n{v}\r\n")
}

fn linha(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    [
        par(0, "LINE"),
        par(8, "CARIMBO"),
        par(10, x0),
        par(20, y0),
        par(30, 0),
        par(11, x1),
        par(21, y1),
        par(31, 0),
    ]
    .concat()
}

/// Um retângulo de quatro linhas de `(0,0)` a `(l, a)`.
fn retangulo(l: f64, a: f64) -> String {
    [
        linha(0.0, 0.0, l, 0.0),
        linha(l, 0.0, l, a),
        linha(l, a, 0.0, a),
        linha(0.0, a, 0.0, 0.0),
    ]
    .concat()
}

fn attdef(etiqueta: &str, valor: &str, x: f64, y: f64, altura: f64) -> String {
    [
        par(0, "ATTDEF"),
        par(8, "CARIMBO"),
        par(10, x),
        par(20, y),
        par(30, 0),
        par(40, altura),
        par(1, valor),
        par(3, etiqueta),
        par(2, etiqueta),
        par(70, 0),
    ]
    .concat()
}

fn insercao(bloco: &str, x: f64, y: f64) -> String {
    [
        par(0, "INSERT"),
        par(8, "CARIMBO"),
        par(2, bloco),
        par(10, x),
        par(20, y),
        par(30, 0),
    ]
    .concat()
}

fn bloco_dxf(nome: &str, base: (f64, f64), conteudo: &str) -> String {
    [
        par(0, "BLOCK"),
        par(8, "0"),
        par(2, nome),
        par(70, 0),
        par(10, base.0),
        par(20, base.1),
        par(30, 0),
        par(3, nome),
        conteudo.to_owned(),
        par(0, "ENDBLK"),
        par(8, "0"),
    ]
    .concat()
}

fn camadas() -> String {
    [
        par(0, "SECTION"),
        par(2, "TABLES"),
        par(0, "TABLE"),
        par(2, "LAYER"),
        par(70, 2),
        par(0, "LAYER"),
        par(2, "0"),
        par(70, 0),
        par(62, 7),
        par(6, "Continuous"),
        par(0, "LAYER"),
        par(2, "CARIMBO"),
        par(70, 0),
        par(62, 3),
        par(6, "Continuous"),
        par(0, "ENDTAB"),
        par(0, "ENDSEC"),
    ]
    .concat()
}

struct Arquivo {
    unidade: Option<i32>,
    insbase: Option<(f64, f64)>,
    blocos: String,
    modelo: String,
}

impl Arquivo {
    fn novo() -> Self {
        Arquivo {
            unidade: Some(4),
            insbase: None,
            blocos: String::new(),
            modelo: String::new(),
        }
    }

    fn texto(&self) -> String {
        let mut s = String::new();
        s += &par(0, "SECTION");
        s += &par(2, "HEADER");
        s += &par(9, "$ACADVER");
        s += &par(1, "AC1015");
        s += &par(9, "$DWGCODEPAGE");
        s += &par(3, "ANSI_1252");
        if let Some((x, y)) = self.insbase {
            s += &par(9, "$INSBASE");
            s += &par(10, x);
            s += &par(20, y);
            s += &par(30, 0);
        }
        if let Some(u) = self.unidade {
            s += &par(9, "$INSUNITS");
            s += &par(70, u);
        }
        s += &par(0, "ENDSEC");
        s += &camadas();
        s += &par(0, "SECTION");
        s += &par(2, "BLOCKS");
        s += &self.blocos;
        s += &par(0, "ENDSEC");
        s += &par(0, "SECTION");
        s += &par(2, "ENTITIES");
        s += &self.modelo;
        s += &par(0, "ENDSEC");
        s += &par(0, "EOF");
        s
    }

    fn bytes(&self) -> Vec<u8> {
        self.texto().into_bytes()
    }
}

fn importar(a: &Arquivo) -> CarimboImportado {
    importar_carimbo_dxf(&a.bytes(), &OpcoesDaImportacao::default()).expect("importar")
}

fn etiquetas(c: &CandidatoDeCarimbo) -> Vec<&str> {
    c.campos.iter().map(|f| f.etiqueta.as_str()).collect()
}

fn sugestoes(c: &CandidatoDeCarimbo) -> Vec<DestinoDoCampo> {
    c.campos.iter().map(|f| f.sugestao).collect()
}

fn alguem_diz(avisos: &[String], trecho: &str) -> bool {
    avisos.iter().any(|a| a.contains(trecho))
}

// ---------------------------------------------------------------------------------------
// Blocos e WBLOCK
// ---------------------------------------------------------------------------------------

#[test]
fn bloco_nomeado_com_atributos_em_mm_vira_candidato_e_so_ele() {
    let mut a = Arquivo::novo();
    a.blocos += &bloco_dxf(
        "CARIMBO-EMPRESA",
        (0.0, 0.0),
        &[
            retangulo(175.0, 80.0),
            attdef("PROJETO", "Obra", 5.0, 60.0, 4.0),
            attdef("DESENHISTA", "", 5.0, 40.0, 3.0),
        ]
        .concat(),
    );
    // Um bloco sem atributo, um anônimo e um vazio: não são oferecidos.
    a.blocos += &bloco_dxf("PORTA", (0.0, 0.0), &retangulo(900.0, 40.0));
    a.blocos += &bloco_dxf("*U1", (0.0, 0.0), &retangulo(10.0, 10.0));
    a.blocos += &bloco_dxf("VAZIO", (0.0, 0.0), "");
    let r = importar(&a);
    assert_eq!(r.candidatos.len(), 1, "{:?}", r.avisos);
    let c = &r.candidatos[0];
    assert_eq!(c.nome, "CARIMBO-EMPRESA");
    assert_eq!(c.origem, OrigemDoCandidato::Bloco);
    assert_eq!((c.largura_mm, c.altura_mm), (175.0, 80.0));
    assert_eq!(etiquetas(c), ["PROJETO", "DESENHISTA"]);
    assert_eq!(
        sugestoes(c),
        [
            DestinoDoCampo::Automatico(CampoAutomatico::Projeto),
            DestinoDoCampo::AMao
        ]
    );
    assert!(c.avisos.is_empty(), "mm sem aviso: {:?}", c.avisos);
    assert_eq!(c.campos[0].valor_padrao, "Obra");
    assert!(c.pacote.dependencias.is_empty());
    // A camada do carimbo vem junto, com a definição do arquivo.
    assert_eq!(c.pacote.camadas.len(), 1);
    assert_eq!(c.pacote.camadas[0].nome, "CARIMBO");
    assert_eq!(c.pacote.camadas[0].cor, 3);
}

#[test]
fn wblock_em_polegadas_vira_o_bloco_do_modelo_em_mm_com_o_insbase() {
    let mut a = Arquivo::novo();
    a.unidade = Some(1);
    a.insbase = Some((1.0, 2.0));
    a.modelo = [
        retangulo(7.0, 3.5),
        attdef("Obra", "Nome da obra", 0.5, 3.0, 0.2),
        attdef("PROPRIETARIO", "", 0.5, 2.5, 0.2),
        attdef("Endereço", "", 0.5, 2.0, 0.2),
        attdef("DESENHISTA", "", 0.5, 1.5, 0.2),
    ]
    .concat();
    let o = OpcoesDaImportacao {
        nome_do_arquivo: Some("C:\\Empresa\\Carimbo da Empresa.dxf".into()),
        ..OpcoesDaImportacao::default()
    };
    let r = importar_carimbo_dxf(&a.bytes(), &o).expect("importar");
    assert_eq!(r.candidatos.len(), 1);
    let c = &r.candidatos[0];
    assert_eq!(c.origem, OrigemDoCandidato::EspacoDoModelo);
    assert_eq!(c.nome, "Carimbo da Empresa");
    assert_eq!(c.pacote.nome(), "Carimbo da Empresa");
    assert!((c.largura_mm - 177.8).abs() < 1e-6, "{}", c.largura_mm);
    assert!((c.altura_mm - 88.9).abs() < 1e-6, "{}", c.altura_mm);
    assert!(alguem_diz(&c.avisos, "polegadas"), "{:?}", c.avisos);
    // A base de inserção é o INSBASE, em mm.
    assert!((c.pacote.bloco.ponto_base.x - 25.4).abs() < 1e-9);
    assert!((c.pacote.bloco.ponto_base.y - 50.8).abs() < 1e-9);
    // O texto dos atributos acompanha: 0,2 pol = 5,08 mm.
    let alturas: Vec<f64> = c
        .pacote
        .bloco
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::DefinicaoAtributo(d) => Some(d.texto.altura),
            _ => None,
        })
        .collect();
    assert!(
        alturas.iter().all(|h| (h - 5.08).abs() < 1e-9),
        "{alturas:?}"
    );
    assert_eq!(
        sugestoes(c),
        [
            DestinoDoCampo::Automatico(CampoAutomatico::Projeto),
            DestinoDoCampo::Automatico(CampoAutomatico::Cliente),
            DestinoDoCampo::Automatico(CampoAutomatico::Endereco),
            DestinoDoCampo::AMao,
        ]
    );
    assert!(c.campos[0].por_apelido && c.campos[1].por_apelido && !c.campos[2].por_apelido);
}

#[test]
fn wblock_em_milimetros_sem_nome_de_arquivo_usa_o_nome_padrao() {
    let mut a = Arquivo::novo();
    a.modelo = [retangulo(175.0, 80.0), attdef("TITULO", "", 5.0, 5.0, 4.0)].concat();
    let r = importar(&a);
    assert_eq!(r.candidatos[0].nome, "CARIMBO-IMPORTADO");
    assert_eq!(
        (r.candidatos[0].largura_mm, r.candidatos[0].altura_mm),
        (175.0, 80.0)
    );
}

#[test]
fn centimetros_metros_e_pes_convertem_e_sem_unidade_vira_mm_com_aviso() {
    for (unidade, fator) in [(5, 10.0), (6, 1000.0), (2, 304.8)] {
        let mut a = Arquivo::novo();
        a.unidade = Some(unidade);
        a.modelo = [retangulo(0.5, 0.25), attdef("FOLHA", "", 0.1, 0.1, 0.05)].concat();
        let c = &importar(&a).candidatos[0];
        assert!(
            (c.largura_mm - 0.5 * fator).abs() < 1e-6,
            "unidade {unidade}"
        );
        assert!((c.altura_mm - 0.25 * fator).abs() < 1e-6);
    }
    let mut a = Arquivo::novo();
    a.unidade = None;
    a.modelo = [retangulo(175.0, 80.0), attdef("FOLHA", "", 1.0, 1.0, 4.0)].concat();
    let c = &importar(&a).candidatos[0];
    assert_eq!(c.largura_mm, 175.0);
    assert!(alguem_diz(&c.avisos, "não diz a unidade"), "{:?}", c.avisos);
}

#[test]
fn sem_atributo_o_arquivo_e_aceito_com_o_aviso_de_carimbo_sem_campos() {
    let mut a = Arquivo::novo();
    a.modelo = retangulo(175.0, 80.0);
    let r = importar(&a);
    let c = &r.candidatos[0];
    assert!(c.campos.is_empty());
    assert!(alguem_diz(&c.avisos, "sem campos"), "{:?}", c.avisos);
}

#[test]
fn arquivo_com_modelo_e_blocos_oferece_o_modelo_primeiro() {
    let mut a = Arquivo::novo();
    a.blocos += &bloco_dxf(
        "OUTRO",
        (0.0, 0.0),
        &[retangulo(50.0, 20.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat(),
    );
    a.modelo = [retangulo(175.0, 80.0), attdef("TITULO", "", 5.0, 5.0, 4.0)].concat();
    let r = importar(&a);
    assert_eq!(r.candidatos.len(), 2);
    assert_eq!(r.candidatos[0].origem, OrigemDoCandidato::EspacoDoModelo);
    assert_eq!(r.candidatos[1].nome, "OUTRO");
}

#[test]
fn blocos_aninhados_vem_junto_dependencias_primeiro_e_na_mesma_escala() {
    let mut a = Arquivo::novo();
    a.unidade = Some(5); // cm
    a.blocos += &bloco_dxf("LOGO", (0.0, 0.0), &retangulo(2.0, 1.0));
    a.blocos += &bloco_dxf(
        "MOLDURA",
        (0.0, 0.0),
        &[retangulo(17.5, 8.0), insercao("LOGO", 1.0, 1.0)].concat(),
    );
    a.blocos += &bloco_dxf(
        "CARIMBO",
        (0.0, 0.0),
        &[
            insercao("MOLDURA", 0.0, 0.0),
            attdef("PROJETO", "", 0.5, 6.0, 0.4),
        ]
        .concat(),
    );
    let r = importar(&a);
    // Só o CARIMBO tem ATTDEF.
    assert_eq!(r.candidatos.len(), 1);
    let c = &r.candidatos[0];
    let nomes: Vec<&str> = c
        .pacote
        .dependencias
        .iter()
        .map(|b| b.nome.as_str())
        .collect();
    assert_eq!(nomes, ["LOGO", "MOLDURA"], "dependências primeiro");
    assert!((c.largura_mm - 175.0).abs() < 1e-6, "{}", c.largura_mm);
    // A inserção do LOGO dentro da MOLDURA: posição em mm, escala da inserção intacta.
    let moldura = &c.pacote.dependencias[1];
    let ins = moldura
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Insercao(i) => Some(i.clone()),
            _ => None,
        })
        .expect("inserção do logo");
    assert_eq!(ins.nome_bloco, "LOGO");
    assert!((ins.posicao.x - 10.0).abs() < 1e-9 && (ins.posicao.y - 10.0).abs() < 1e-9);
    assert_eq!(ins.escala, Vetor3D::novo(1.0, 1.0, 1.0));
}

#[test]
fn nome_de_bloco_com_caractere_proibido_e_limpo() {
    assert_eq!(
        limpar_nome_de_bloco("A<B>/C\\D\"E:F;G?H*I|J=K,L`M"),
        "A_B__C_D_E_F_G_H_I_J_K_L_M"
    );
    assert_eq!(limpar_nome_de_bloco("  "), "CARIMBO");
    assert_eq!(limpar_nome_de_bloco("*U12"), "_U12");
    assert_eq!(limpar_nome_de_bloco(&"x".repeat(300)).chars().count(), 100);
    let mut a = Arquivo::novo();
    a.blocos += &bloco_dxf(
        "CARIMBO:A/B",
        (0.0, 0.0),
        &[retangulo(50.0, 20.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat(),
    );
    let r = importar(&a);
    assert_eq!(r.candidatos[0].nome, "CARIMBO_A_B");
}

// ---------------------------------------------------------------------------------------
// Casamento das etiquetas
// ---------------------------------------------------------------------------------------

#[test]
fn casamento_ignora_caixa_acento_e_separadores() {
    use CampoAutomatico::*;
    let casa = |t: &str| casar_etiqueta(t).map(|(c, _)| c);
    assert_eq!(casa("projeto"), Some(Projeto));
    assert_eq!(casa("Endereço"), Some(Endereco));
    assert_eq!(casa("ENDEREÇO"), Some(Endereco));
    assert_eq!(casa("Responsável"), Some(Responsavel));
    assert_eq!(casa("REVISÃO"), Some(Revisao));
    assert_eq!(casa("TÍTULO"), Some(Titulo));
    assert_eq!(casa("Nome do Projeto"), Some(Projeto));
    assert_eq!(casa("NOME_PROJETO"), Some(Projeto));
    assert_eq!(casa("resp. técnico"), Some(Responsavel));
    assert_eq!(casa("RESP-TECNICO"), Some(Responsavel));
    assert_eq!(casa("ESC"), Some(EscalaDasVistas));
    assert_eq!(casa("ESCALA"), Some(EscalaDasVistas));
    assert_eq!(casa("PRANCHA"), Some(Folha));
    assert_eq!(casa("contratante"), Some(Cliente));
    assert_eq!(casa("LOCAL"), Some(Endereco));
    assert_eq!(casa("REV"), Some(Revisao));
    assert_eq!(casa("CONTEUDO"), Some(Titulo));
    assert_eq!(casa("ASSUNTO"), Some(Titulo));
    // Ambíguas ou livres: não casam.
    for livre in [
        "DESENHISTA",
        "DESCRICAO",
        "RT",
        "PROJETISTA",
        "FASE",
        "",
        "  ",
        "___",
    ] {
        assert_eq!(casa(livre), None, "{livre:?}");
    }
    // O casamento exato não é "por apelido"; o apelido é.
    assert_eq!(casar_etiqueta("PROJETO"), Some((Projeto, false)));
    assert_eq!(casar_etiqueta("OBRA"), Some((Projeto, true)));
}

#[test]
fn a_lista_de_apelidos_nao_repete_chave_nem_colide_com_campo_de_outro() {
    let mut vistas = std::collections::HashSet::new();
    for (chave, campo) in APELIDOS_DAS_ETIQUETAS {
        assert!(vistas.insert(*chave), "apelido repetido: {chave}");
        assert_eq!(
            chave_da_etiqueta(chave),
            *chave,
            "a chave já é normal: {chave}"
        );
        for c in CampoAutomatico::TODOS {
            if chave_da_etiqueta(c.etiqueta()) == *chave {
                panic!("o apelido {chave} é a etiqueta de {c:?}");
            }
        }
        let _ = campo;
    }
}

#[test]
fn etiqueta_vazia_ou_repetida_e_avisada_e_fica_a_mao_ou_casa_igual() {
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(175.0, 80.0),
        attdef("", "x", 5.0, 70.0, 3.0),
        attdef("DESENHISTA", "", 5.0, 60.0, 3.0),
        attdef("desenhista", "", 5.0, 50.0, 3.0),
        attdef("PROJETO", "", 5.0, 40.0, 3.0),
        attdef("OBRA", "", 5.0, 30.0, 3.0),
    ]
    .concat();
    let r = importar(&a);
    let c = &r.candidatos[0];
    assert!(c.campos[0].vazia);
    assert_eq!(c.campos[0].sugestao, DestinoDoCampo::AMao);
    assert!(c.campos[1].repetida && c.campos[2].repetida);
    assert!(
        !c.campos[3].repetida,
        "PROJETO e OBRA são etiquetas diferentes"
    );
    // Duas etiquetas para o mesmo automático: permitido.
    assert_eq!(c.campos[3].sugestao, c.campos[4].sugestao);
    assert!(alguem_diz(&c.avisos, "etiqueta vazia"), "{:?}", c.avisos);
    assert!(alguem_diz(&c.avisos, "repetidas"), "{:?}", c.avisos);
}

#[test]
fn com_destinos_reescreve_a_etiqueta_do_automatico_e_preserva_a_livre() {
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(175.0, 80.0),
        attdef("Obra", "", 5.0, 70.0, 3.0),
        attdef("DESENHISTA", "", 5.0, 60.0, 3.0),
        attdef("", "", 5.0, 50.0, 3.0),
        attdef("DATA", "", 5.0, 40.0, 3.0),
        attdef("Fase", "", 5.0, 30.0, 3.0),
    ]
    .concat();
    let c = &importar(&a).candidatos[0];
    // O usuário troca: "Fase" vira o título (automático) e a DATA vira à mão.
    let mut destinos = c.destinos_sugeridos();
    destinos[4] = DestinoDoCampo::Automatico(CampoAutomatico::Titulo);
    destinos[3] = DestinoDoCampo::AMao;
    let novo = c.pacote.com_destinos(&destinos).expect("destinos");
    assert_eq!(
        novo.etiquetas(),
        ["PROJETO", "DESENHISTA", "CAMPO_3", "DATA_A_MAO", "TITULO"]
    );
    // O original não muda.
    assert_eq!(c.pacote.etiquetas()[0], "Obra");
    // Tamanho errado: erro.
    assert_eq!(
        c.pacote.com_destinos(&destinos[..2]),
        Err(ErroDoCarimbo::DestinosNaoConferem {
            esperados: 5,
            recebidos: 2
        })
    );
    // Duas etiquetas para o mesmo automático: as duas viram a mesma.
    let mut d2 = c.destinos_sugeridos();
    d2[1] = DestinoDoCampo::Automatico(CampoAutomatico::Projeto);
    let dois = c.pacote.com_destinos(&d2).unwrap().etiquetas();
    assert_eq!(&dois[..2], ["PROJETO", "PROJETO"]);
    // Etiqueta comprida demais para o projeto: cortada em 64.
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(175.0, 80.0),
        attdef(&"L".repeat(300), "", 5.0, 70.0, 3.0),
    ]
    .concat();
    let c = &importar(&a).candidatos[0];
    let novo = c.pacote.com_destinos(&c.destinos_sugeridos()).unwrap();
    assert_eq!(novo.etiquetas()[0].chars().count(), 64);
}

// ---------------------------------------------------------------------------------------
// Hostis (B6)
// ---------------------------------------------------------------------------------------

#[test]
fn arquivo_binario_vazio_e_truncado_dao_erro_em_portugues() {
    let o = OpcoesDaImportacao::default();
    let binario = b"AutoCAD Binary DXF\r\n\x1a\0\x01\x02\x03".to_vec();
    assert_eq!(
        importar_carimbo_dxf(&binario, &o),
        Err(ErroDoCarimbo::Dxf(ErroDxf::Binario))
    );
    assert_eq!(
        importar_carimbo_dxf(b"", &o),
        Err(ErroDoCarimbo::Dxf(ErroDxf::Vazio))
    );
    // Truncado no meio de um par.
    let mut a = Arquivo::novo();
    a.modelo = [retangulo(175.0, 80.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat();
    let texto = a.texto();
    let cortado = &texto.as_bytes()[..texto.len() / 2];
    // Ou cai no meio de uma linha (par incompleto) ou termina sem ENDSEC: nunca estoura.
    match importar_carimbo_dxf(cortado, &o) {
        Err(e) => assert!(!e.to_string().is_empty()),
        Ok(r) => assert!(!r.candidatos.is_empty()),
    }
    let sem_valor = "0\r\nSECTION\r\n2\r\nENTITIES\r\n0\r\nLINE\r\n8";
    let e = importar_carimbo_dxf(sem_valor.as_bytes(), &o).unwrap_err();
    assert!(
        matches!(e, ErroDoCarimbo::Dxf(ErroDxf::Incompleto { .. })),
        "{e:?}"
    );
    assert!(e.to_string().contains("incompleto"), "{e}");
    // Lixo qualquer.
    let lixo: Vec<u8> = (0..4000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    assert!(importar_carimbo_dxf(&lixo, &o).is_err());
}

#[test]
fn arquivo_gigante_e_recusado_por_tamanho_e_por_numero_de_entidades() {
    let mut a = Arquivo::novo();
    a.modelo = [retangulo(175.0, 80.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat();
    let bytes = a.bytes();
    let pequeno = OpcoesDaImportacao {
        max_bytes: 100,
        ..OpcoesDaImportacao::default()
    };
    let e = importar_carimbo_dxf(&bytes, &pequeno).unwrap_err();
    assert!(matches!(e, ErroDoCarimbo::ArquivoGrande { .. }));
    assert!(e.to_string().contains("limite"));
    let poucas = OpcoesDaImportacao {
        max_entidades: 3,
        ..OpcoesDaImportacao::default()
    };
    let e = importar_carimbo_dxf(&bytes, &poucas).unwrap_err();
    assert_eq!(
        e,
        ErroDoCarimbo::EntidadesDemais {
            total: 5,
            maximo: 3
        }
    );
    // E de verdade: 60 mil linhas passam do teto de candidato, mas o arquivo (400 mil) cabe.
    let mut a = Arquivo::novo();
    a.modelo = (0..60_000)
        .map(|i| linha(0.0, f64::from(i), 10.0, f64::from(i)))
        .collect();
    let e = importar_carimbo_dxf(&a.bytes(), &OpcoesDaImportacao::default()).unwrap_err();
    assert!(matches!(e, ErroDoCarimbo::SemCarimbo(_)), "{e:?}");
    assert!(e.to_string().contains("limite"), "{e}");
}

#[test]
fn bloco_recursivo_tem_o_ciclo_cortado_com_aviso() {
    let mut a = Arquivo::novo();
    a.blocos += &bloco_dxf(
        "A",
        (0.0, 0.0),
        &[
            retangulo(100.0, 50.0),
            insercao("B", 10.0, 10.0),
            insercao("A", 20.0, 20.0),
            attdef("DATA", "", 1.0, 1.0, 3.0),
        ]
        .concat(),
    );
    a.blocos += &bloco_dxf(
        "B",
        (0.0, 0.0),
        &[retangulo(20.0, 10.0), insercao("A", 0.0, 0.0)].concat(),
    );
    let r = importar(&a);
    let c = &r.candidatos[0];
    assert!(
        alguem_diz(&c.avisos, "se insere a si mesmo"),
        "{:?}",
        c.avisos
    );
    // Nenhum ciclo no pacote: o documento dele não tem bloco circular e a medida existe.
    assert!(cad2d::documento::blocos_com_referencia_circular(&c.pacote.em_documento()).is_empty());
    assert_eq!(c.largura_mm, 100.0);
    // Depois de aplicar no desenho também não há ciclo.
    let mut d = modelo::Documento2D::novo();
    incorporar_carimbo(&mut d, &c.pacote);
    assert!(cad2d::documento::blocos_com_referencia_circular(&d).is_empty());
}

#[test]
fn aninhamento_que_multiplica_e_recusado_e_o_muito_fundo_e_cortado() {
    // 30 inserções de 30 inserções de 30 inserções de 30 inserções = 810 mil: recusado.
    let mut a = Arquivo::novo();
    a.blocos += &bloco_dxf("N0", (0.0, 0.0), &retangulo(1.0, 1.0));
    for n in 1..=4 {
        let filhas: String = (0..30)
            .map(|k| insercao(&format!("N{}", n - 1), f64::from(k), 0.0))
            .collect();
        a.blocos += &bloco_dxf(&format!("N{n}"), (0.0, 0.0), &filhas);
    }
    a.modelo = [insercao("N4", 0.0, 0.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat();
    let e = importar_carimbo_dxf(&a.bytes(), &OpcoesDaImportacao::default()).unwrap_err();
    assert!(e.to_string().contains("se repetem"), "{e}");

    // Uma cadeia de 20 níveis: corta no oitavo, com aviso, e o resto sai.
    let mut a = Arquivo::novo();
    for n in 0..20 {
        let filho = if n < 19 {
            insercao(&format!("C{}", n + 1), 0.0, 0.0)
        } else {
            String::new()
        };
        a.blocos += &bloco_dxf(
            &format!("C{n}"),
            (0.0, 0.0),
            &[retangulo(10.0, 10.0), filho].concat(),
        );
    }
    a.modelo = [insercao("C0", 0.0, 0.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat();
    let c = &importar(&a).candidatos[0];
    assert!(alguem_diz(&c.avisos, "além de 8 níveis"), "{:?}", c.avisos);
    assert_eq!(c.pacote.dependencias.len(), MAX_PROFUNDIDADE_DE_BLOCOS);
}

#[test]
fn bloco_inexistente_e_a_insercao_tirada_com_aviso() {
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(100.0, 50.0),
        insercao("NAO_EXISTE", 5.0, 5.0),
        attdef("DATA", "", 1.0, 1.0, 3.0),
    ]
    .concat();
    let c = &importar(&a).candidatos[0];
    assert!(
        alguem_diz(&c.avisos, "não existe no arquivo"),
        "{:?}",
        c.avisos
    );
    assert!(
        !c.pacote
            .bloco
            .entidades
            .iter()
            .any(|e| matches!(e.forma, Forma2D::Insercao(_)))
    );
}

#[test]
fn unidade_absurda_vira_mm_com_aviso_e_carimbo_de_100_m_avisa_que_nao_cabe() {
    let mut a = Arquivo::novo();
    a.unidade = Some(7); // quilômetros: sem sentido para um carimbo
    a.modelo = [retangulo(175.0, 80.0), attdef("DATA", "", 1.0, 1.0, 3.0)].concat();
    let c = &importar(&a).candidatos[0];
    assert_eq!(c.largura_mm, 175.0);
    assert!(alguem_diz(&c.avisos, "não faz sentido"), "{:?}", c.avisos);

    // 100 m de largura: aceito, com o aviso de que não cabe num A0.
    let mut a = Arquivo::novo();
    a.unidade = Some(6);
    a.modelo = [retangulo(100.0, 20.0), attdef("DATA", "", 1.0, 1.0, 1.0)].concat();
    let c = &importar(&a).candidatos[0];
    assert_eq!(c.largura_mm, 100_000.0);
    assert!(
        alguem_diz(&c.avisos, "não cabe nem numa folha A0"),
        "{:?}",
        c.avisos
    );

    // Absurdo de verdade (1 000 km): recusado, e a razão chega no erro.
    let mut a = Arquivo::novo();
    a.unidade = Some(6);
    a.modelo = [retangulo(1.0e6, 20.0), attdef("DATA", "", 1.0, 1.0, 1.0)].concat();
    let e = importar_carimbo_dxf(&a.bytes(), &OpcoesDaImportacao::default()).unwrap_err();
    assert!(e.to_string().contains("não é de um carimbo"), "{e}");
}

#[test]
fn numero_nao_finito_ou_gigante_nao_chega_ao_pacote() {
    let o = OpcoesDaImportacao::default();
    // "1e999" o leitor recusa: a linha é pulada (modo de recuperação) e o aviso diz qual.
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(175.0, 80.0),
        attdef("DATA", "", 1.0, 1.0, 3.0),
        linha(0.0, 0.0, 1.0, 5.0).replace("\r\n1\r\n21", "\r\n1e999\r\n21"),
    ]
    .concat();
    assert!(a.texto().contains("1e999"));
    let r = importar_carimbo_dxf(&a.bytes(), &o).expect("importar");
    assert!(alguem_diz(&r.avisos, "número inválido"), "{:?}", r.avisos);
    let c = &r.candidatos[0];
    assert_eq!(
        (c.largura_mm, c.altura_mm),
        (175.0, 80.0),
        "a linha estragada ficou de fora"
    );
    // Finito no arquivo e infinito depois de converter (1e308 pol x 25,4): o candidato é recusado.
    let mut a = Arquivo::novo();
    a.unidade = Some(1);
    a.modelo = [
        retangulo(7.0, 3.0),
        attdef("DATA", "", 1.0, 1.0, 0.1),
        linha(0.0, 0.0, 1.0e308, 5.0),
    ]
    .concat();
    let e = importar_carimbo_dxf(&a.bytes(), &o).unwrap_err();
    assert!(matches!(e, ErroDoCarimbo::SemCarimbo(_)), "{e:?}");
    // Gigante e finito (1e300 mm): recusado por medida.
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(175.0, 80.0),
        attdef("DATA", "", 1.0, 1.0, 3.0),
        linha(0.0, 0.0, 1.0e300, 5.0),
    ]
    .concat();
    let e = importar_carimbo_dxf(&a.bytes(), &o).unwrap_err();
    assert!(
        e.to_string().contains("não é de um carimbo") || e.to_string().contains("finito"),
        "{e}"
    );
}

#[test]
fn texto_em_windows_1252_chega_certo_e_casa_pela_etiqueta_sem_acento() {
    let mut a = Arquivo::novo();
    a.modelo = [
        retangulo(175.0, 80.0),
        attdef("ENDEREÇO", "Rua São João, 12", 5.0, 70.0, 3.0),
        attdef("Responsável", "", 5.0, 60.0, 3.0),
    ]
    .concat();
    // Do jeito do AutoCAD antigo: um byte por letra, página 1252.
    let texto = a.texto();
    let mut bytes = Vec::new();
    for c in texto.chars() {
        match c {
            'Ç' => bytes.push(0xC7),
            'ã' => bytes.push(0xE3),
            'á' => bytes.push(0xE1),
            'é' => bytes.push(0xE9),
            c if c.is_ascii() => bytes.push(c as u8),
            outro => panic!("letra não prevista no teste: {outro}"),
        }
    }
    assert!(
        std::str::from_utf8(&bytes).is_err(),
        "o teste precisa de bytes que não são UTF-8"
    );
    let c = &importar_carimbo_dxf(&bytes, &OpcoesDaImportacao::default())
        .expect("importar")
        .candidatos[0];
    assert_eq!(c.campos[0].etiqueta, "ENDEREÇO");
    assert_eq!(c.campos[0].valor_padrao, "Rua São João, 12");
    assert_eq!(
        sugestoes(c),
        [
            DestinoDoCampo::Automatico(CampoAutomatico::Endereco),
            DestinoDoCampo::Automatico(CampoAutomatico::Responsavel)
        ]
    );
    // Ao aplicar, a etiqueta vira a sem acento.
    let novo = c.pacote.com_destinos(&c.destinos_sugeridos()).unwrap();
    assert_eq!(novo.etiquetas(), ["ENDERECO", "RESPONSAVEL"]);
}

#[test]
fn cota_e_janela_dentro_do_carimbo_ficam_de_fora_com_aviso() {
    // Pelo nosso gravador: um documento com bloco, uma cota e uma janela dentro dele não existe
    // no formato; basta a cota. Monta o documento direto.
    let mut doc = modelo::Documento2D::novo();
    let mut b = Bloco::novo("COM_COTA");
    b.entidades.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(100.0, 0.0, 0.0),
    })));
    b.entidades
        .push(Entidade2D::nova(Forma2D::DefinicaoAtributo(
            DefinicaoAtributo {
                texto: Texto {
                    altura: 3.0,
                    ..Texto::default()
                },
                etiqueta: "DATA".into(),
                ..DefinicaoAtributo::default()
            },
        )));
    b.entidades
        .push(Entidade2D::nova(Forma2D::Cota(modelo::Cota::default())));
    doc.blocos.push(b);
    let g = gravar_dxf(&doc).expect("gravar");
    let c = &importar_carimbo_dxf(&g.bytes, &OpcoesDaImportacao::default())
        .expect("importar")
        .candidatos[0];
    // Pode ter sido descartada na gravação ou na importação; o pacote nunca a tem.
    assert!(
        !c.pacote
            .bloco
            .entidades
            .iter()
            .any(|e| matches!(e.forma, Forma2D::Cota(_)))
    );
    let _ = Insercao::default();
}

// ---------------------------------------------------------------------------------------
// Incorporar no documento
// ---------------------------------------------------------------------------------------

fn pacote_de_teste() -> PacoteDoCarimbo {
    let mut a = Arquivo::novo();
    a.blocos += &bloco_dxf("LOGO", (0.0, 0.0), &retangulo(20.0, 10.0));
    a.modelo = [
        retangulo(175.0, 80.0),
        insercao("LOGO", 5.0, 5.0),
        attdef("OBRA", "", 5.0, 60.0, 4.0),
        attdef("DESENHISTA", "", 5.0, 50.0, 3.0),
    ]
    .concat();
    let c = &importar(&a).candidatos[0];
    c.pacote.com_destinos(&c.destinos_sugeridos()).unwrap()
}

#[test]
fn incorporar_poe_bloco_e_dependencias_tabelas_e_ids_novos_e_nao_duplica() {
    let p = pacote_de_teste();
    let mut d = modelo::Documento2D::novo();
    let r = incorporar_carimbo(&mut d, &p);
    assert_eq!(r.nome_do_bloco, p.nome());
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let nomes: Vec<&str> = d.blocos.iter().map(|b| b.nome.as_str()).collect();
    assert_eq!(nomes, ["LOGO", p.nome()]);
    assert!(d.camada("CARIMBO").is_some());
    // As etiquetas reescritas estão no bloco do desenho.
    let tags: Vec<String> = d
        .bloco(p.nome())
        .unwrap()
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::DefinicaoAtributo(a) => Some(a.etiqueta.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(tags, ["PROJETO", "DESENHISTA"]);
    // Ids únicos no documento e diferentes dos do pacote.
    let ids: std::collections::HashSet<_> = d.listas().flatten().map(|e| e.id).collect();
    assert_eq!(
        ids.len(),
        d.listas().map(<[Entidade2D]>::len).sum::<usize>()
    );
    assert!(p.bloco.entidades.iter().all(|e| !ids.contains(&e.id)));
    // De novo: nada muda.
    let antes = d.clone();
    let r2 = incorporar_carimbo(&mut d, &p);
    assert_eq!(r2.nome_do_bloco, p.nome());
    assert!(r2.avisos.is_empty());
    assert_eq!(d, antes, "mesmo conteúdo: reaproveitado, sem cópia");
}

#[test]
fn incorporar_com_bloco_de_mesmo_nome_e_outro_conteudo_renomeia_e_avisa() {
    let p = pacote_de_teste();
    let mut d = modelo::Documento2D::novo();
    // O desenho já tem um LOGO e um bloco com o nome do carimbo, diferentes.
    let mut logo = Bloco::novo("LOGO");
    logo.entidades.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(1.0, 1.0, 0.0),
    })));
    d.blocos.push(logo.clone());
    let mut igual_ao_nome = Bloco::novo(p.nome());
    igual_ao_nome.entidades = logo.entidades.clone();
    d.blocos.push(igual_ao_nome);
    let r = incorporar_carimbo(&mut d, &p);
    assert_eq!(r.nome_do_bloco, format!("{}_2", p.nome()));
    assert!(
        alguem_diz(&r.avisos, "já existe no desenho com outro conteúdo"),
        "{:?}",
        r.avisos
    );
    // O carimbo novo aponta para o LOGO renomeado, não para o do desenho.
    let carimbo = d.bloco(&r.nome_do_bloco).unwrap();
    let alvo = carimbo
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Insercao(i) => Some(i.nome_bloco.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(alvo, "LOGO_2");
    assert!(d.bloco("LOGO_2").is_some());
    // E uma terceira vez reaproveita os renomeados.
    let n = d.blocos.len();
    let r3 = incorporar_carimbo(&mut d, &p);
    assert_eq!(r3.nome_do_bloco, r.nome_do_bloco);
    assert_eq!(d.blocos.len(), n);
}

#[test]
fn incorporar_camada_com_outra_definicao_deixa_a_do_desenho_e_avisa() {
    let p = pacote_de_teste();
    let mut d = modelo::Documento2D::novo();
    let mut c = modelo::Camada::nova("CARIMBO");
    c.cor = 1;
    d.camadas.push(c);
    let r = incorporar_carimbo(&mut d, &p);
    assert_eq!(d.camada("CARIMBO").unwrap().cor, 1, "vale a do desenho");
    assert!(
        alguem_diz(&r.avisos, "camada «CARIMBO» já existe"),
        "{:?}",
        r.avisos
    );
}

#[test]
fn o_pacote_grava_em_dxf_e_volta_a_ser_importado_com_as_etiquetas_certas() {
    // O carimbo da empresa vai para disco como DXF do nosso gravador (parte 2): volta igual.
    let p = pacote_de_teste();
    let g = gravar_dxf(&p.em_documento()).expect("gravar");
    let r = importar_carimbo_dxf(&g.bytes, &OpcoesDaImportacao::default()).expect("importar");
    let c = r
        .candidatos
        .iter()
        .find(|c| c.nome == p.nome())
        .expect("o bloco do carimbo");
    assert_eq!(etiquetas(c), ["PROJETO", "DESENHISTA"]);
    assert_eq!(
        sugestoes(c),
        [
            DestinoDoCampo::Automatico(CampoAutomatico::Projeto),
            DestinoDoCampo::AMao
        ]
    );
    assert_eq!(c.pacote.dependencias.len(), 1);
    assert_eq!((c.largura_mm, c.altura_mm), (175.0, 80.0));
}
