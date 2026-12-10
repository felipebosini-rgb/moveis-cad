//! Regressões da revisão dos leitores de OBJ, 3DS e Collada. Cada módulo cobre os itens
//! da revisão que dizem respeito ao formato (o número do item vem no nome do teste).

mod collada_comum;
mod tres_ds_comum;

mod obj {
    use importador::cena::{Cena, ErroCena, Opcoes};
    use importador::obj::{ErroObj, ler_obj};
    use importador::recursos::{RecursosEmMemoria, SemRecursos};

    /// Caixa `c x l x e` (8 vértices e 6 quadriláteros).
    fn caixa(c: f64, l: f64, e: f64) -> String {
        let v = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        let mut t = String::new();
        for p in v {
            t += &format!("v {} {} {}\n", p[0], p[1], p[2]);
        }
        for f in [
            [1, 4, 3, 2],
            [5, 6, 7, 8],
            [1, 2, 6, 5],
            [4, 8, 7, 3],
            [1, 5, 8, 4],
            [2, 3, 7, 6],
        ] {
            t += &format!("f {} {} {} {}\n", f[0], f[1], f[2], f[3]);
        }
        t
    }

    fn ler(texto: &str, recursos: &RecursosEmMemoria) -> Result<Cena, ErroObj> {
        ler_obj(texto.as_bytes(), recursos, &Opcoes::default())
    }

    fn ler_sem_recursos(texto: &str) -> Result<Cena, ErroObj> {
        ler_obj(texto.as_bytes(), &SemRecursos, &Opcoes::default())
    }

    fn mtl_madeira() -> RecursosEmMemoria {
        RecursosEmMemoria::novo().com(
            "cozinha.mtl",
            b"newmtl MDF\nKd 1 0 0\nmap_Kd madeira.jpg\n".to_vec(),
        )
    }

    // -- item 1 ------------------------------------------------------------------

    #[test]
    fn item1_cerquilha_grudada_em_numero_do_msvc_e_erro_com_a_linha() {
        for numero in ["1.#INF00", "-1.#IND00", "1.#QNAN0"] {
            let texto = format!("v 0 0 0\nv 1 0 0\nv 0 1 {numero}\nf 1 2 3\n");
            match ler_sem_recursos(&texto) {
                Err(ErroObj::NumeroInvalido { linha, texto }) => {
                    assert_eq!(linha, 3, "{numero}");
                    assert_eq!(texto, numero);
                }
                outro => panic!("{numero}: {:?}", outro.map(|_| ())),
            }
        }
        // Também em `vt`.
        match ler_sem_recursos("vt 0.5 1.#IND00\n") {
            Err(ErroObj::NumeroInvalido { linha: 1, .. }) => {}
            outro => panic!("{:?}", outro.map(|_| ())),
        }
    }

    #[test]
    fn item1_cerquilha_depois_de_espaco_ainda_e_comentario() {
        let texto = "v 0 0 0 # origem\nv 1 0 0\t#x\nv 0 1 0 #\nf 1 2 3 # triângulo\n";
        let cena = ler_sem_recursos(texto).unwrap();
        assert_eq!(cena.malhas[0].triangulos.len(), 1);
    }

    // -- item 7 ------------------------------------------------------------------

    #[test]
    fn item7_comentario_terminado_em_barra_nao_engole_a_linha_seguinte() {
        let texto = format!(
            "# Exportado de C:\\Projetos\\Cozinha\\\nmtllib cozinha.mtl\no Lateral\nusemtl MDF\n{}",
            caixa(600.0, 400.0, 18.0)
        );
        let cena = ler(&texto, &mtl_madeira()).unwrap();
        assert_eq!(cena.texturas.len(), 1, "o mtllib da 2ª linha tem de valer");
        assert_eq!(cena.materiais[0].cor_base, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            cena.gerador.as_deref(),
            Some("Exportado de C:\\Projetos\\Cozinha\\")
        );
    }

    #[test]
    fn item7_continuacao_de_linha_de_dados_continua_valendo() {
        let texto = "v 0 0 0\nv 600 0 0\nv 600 400 \\\n 0\nf 1 2 3\n";
        let cena = ler_sem_recursos(texto).unwrap();
        assert_eq!(cena.malhas[0].triangulos.len(), 1);
    }

    // -- item 8 ------------------------------------------------------------------

    #[test]
    fn item8_comentario_no_fim_de_mtllib_usemtl_o_e_g_nao_entra_no_nome() {
        let texto = format!(
            "mtllib cozinha.mtl # materiais\nusemtl MDF # branco\no Lateral # peça\ng Esq # grupo\n{}",
            caixa(600.0, 400.0, 18.0)
        );
        let cena = ler(&texto, &mtl_madeira()).unwrap();
        assert_eq!(cena.materiais[0].nome.as_deref(), Some("MDF"));
        assert_eq!(cena.texturas.len(), 1, "o mtl deveria ter sido achado");
        assert_eq!(cena.nos[0].nome.as_deref(), Some("Lateral/Esq"));
        assert!(
            cena.avisos
                .iter()
                .all(|a| !a.contains("não foi encontrado")),
            "{:?}",
            cena.avisos
        );
    }

    #[test]
    fn item8_cerquilha_grudada_no_nome_continua_parte_dele() {
        let texto = format!("usemtl MDF#2\n{}", caixa(600.0, 400.0, 18.0));
        let cena = ler_sem_recursos(&texto).unwrap();
        assert_eq!(cena.materiais[0].nome.as_deref(), Some("MDF#2"));
    }

    // -- item 12 -----------------------------------------------------------------

    #[test]
    fn item12_face_com_menos_de_tres_vertices_e_pulada_com_aviso_agregado() {
        let texto = format!(
            "{}f 1 2\nf 1\nf\nf 1 2 3\n",
            "v 0 0 0\nv 600 0 0\nv 600 400 0\n"
        );
        let cena = ler_sem_recursos(&texto).unwrap();
        assert_eq!(cena.malhas[0].triangulos.len(), 1);
        let avisos: Vec<_> = cena
            .avisos
            .iter()
            .filter(|a| a.contains("3 vértices"))
            .collect();
        assert_eq!(avisos.len(), 1, "{:?}", cena.avisos);
        assert!(avisos[0].contains('3'), "{}", avisos[0]);
    }

    #[test]
    fn item12_indice_de_vertice_fora_do_intervalo_continua_erro_em_face_curta() {
        let texto = "v 0 0 0\nv 1 0 0\nf 1 9\n";
        match ler_sem_recursos(texto) {
            Err(ErroObj::IndiceForaDoIntervalo { linha: 3, .. }) => {}
            outro => panic!("{:?}", outro.map(|_| ())),
        }
    }

    // -- item 5 ------------------------------------------------------------------

    #[test]
    fn item5_numero_de_materiais_e_limitado_por_max_nos_durante_a_leitura() {
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_nos = 5;
        let mut texto = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
        for i in 0..6 {
            texto += &format!("usemtl m{i}\n");
        }
        texto += "f 1 2 3\n";
        match ler_obj(texto.as_bytes(), &SemRecursos, &opcoes) {
            Err(ErroObj::Cena(ErroCena::LimiteExcedido {
                limite,
                valor,
                maximo,
            })) => {
                assert_eq!(limite, "o número de materiais");
                assert_eq!((valor, maximo), (6, 5));
            }
            outro => panic!("{:?}", outro.map(|_| ())),
        }
        // Repetir o nome de um material não conta de novo.
        let mut ok = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
        for i in 0..20 {
            ok += &format!("usemtl m{}\n", i % 5);
        }
        ok += "f 1 2 3\n";
        let cena = ler_obj(ok.as_bytes(), &SemRecursos, &opcoes).unwrap();
        assert_eq!(cena.materiais.len(), 5);
    }

    // -- item 15 -----------------------------------------------------------------

    #[test]
    fn item15_teto_de_trabalho_de_triangulacao_e_de_200_milhoes() {
        // 24 faces de 3000 vértices iguais (degeneradas, então baratas): 24 x 3000² =
        // 216 milhões, acima de 200 milhões e abaixo dos 2 bilhões de antes.
        let mut texto = String::from("v 0 0 0\n");
        let face = format!("f{}\n", " 1".repeat(3000));
        for _ in 0..24 {
            texto += &face;
        }
        match ler_sem_recursos(&texto) {
            Err(ErroObj::Cena(ErroCena::LimiteExcedido { limite, maximo, .. })) => {
                assert_eq!(limite, "o trabalho de triangulação das faces");
                assert_eq!(maximo, 200_000_000);
            }
            outro => panic!("{:?}", outro.map(|_| ())),
        }
    }
}

mod tres_ds {
    use super::tres_ds_comum::*;
    use importador::cena::ErroCena;

    fn com_max_nos(maximo: usize) -> Opcoes {
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_nos = maximo;
        opcoes
    }

    fn ler_com(bytes: &[u8], opcoes: &Opcoes) -> Result<Cena, Erro3ds> {
        ler_3ds(bytes, &SemRecursos, opcoes)
    }

    fn limite_de(erro: Result<Cena, Erro3ds>) -> (&'static str, u64, u64) {
        match erro {
            Err(Erro3ds::Cena(ErroCena::LimiteExcedido {
                limite,
                valor,
                maximo,
            })) => (limite, valor, maximo),
            outro => panic!("esperava LimiteExcedido: {:?}", outro.map(|c| c.nos.len())),
        }
    }

    fn avisos_com(cena: &Cena, trecho: &str) -> Vec<String> {
        cena.avisos
            .iter()
            .filter(|a| a.contains(trecho))
            .cloned()
            .collect()
    }

    // -- item 4 ------------------------------------------------------------------

    #[test]
    fn item4_objeto_cuja_malha_nao_tem_faces_nao_e_guardado() {
        let (v, _) = caixa([0.0; 3], 600.0, 400.0, 18.0);
        let mut editor = vec![painel("Lateral", [0.0; 3], 600.0, 400.0, 18.0)];
        for i in 0..10 {
            editor.push(objeto(&format!("vazio{i}"), &[malha(&[])]));
            editor.push(objeto(
                &format!("sem_faces{i}"),
                &[malha(&[vertices(&v), faces(&[], &[])])],
            ));
        }
        // 21 objetos, mas só um tem faces: cabe em max_nos = 2.
        let cena = ler_com(&arquivo(&editor, &[]), &com_max_nos(2)).unwrap();
        assert_eq!(cena.nos.len(), 1);
        assert_eq!(cena.nos[0].nome.as_deref(), Some("Lateral"));
    }

    #[test]
    fn item4_objetos_com_faces_alem_de_max_nos_dao_erro() {
        let editor: Vec<Vec<u8>> = (0..4)
            .map(|i| painel(&format!("P{i}"), [0.0; 3], 600.0, 400.0, 18.0))
            .collect();
        let erro = ler_com(&arquivo(&editor, &[]), &com_max_nos(3));
        assert_eq!(limite_de(erro), ("o número de nós", 4, 3));
    }

    #[test]
    fn item4_nos_do_keyframer_alem_de_max_nos_dao_erro() {
        let nos: Vec<Vec<u8>> = (0..10)
            .map(|i| no_animado("$$$DUMMY", Some(&format!("D{i}")), i, 0xFFFF))
            .collect();
        let bytes = arquivo(
            &[painel("Lateral", [0.0; 3], 600.0, 400.0, 18.0)],
            &[bloco_de(KEYFRAMER, &nos)],
        );
        let (limite, _, maximo) = limite_de(ler_com(&bytes, &com_max_nos(5)));
        assert_eq!((limite, maximo), ("o número de nós", 5));
    }

    // -- item 5 ------------------------------------------------------------------

    #[test]
    fn item5_numero_de_materiais_e_limitado_por_max_nos() {
        let editor: Vec<Vec<u8>> = (0..4)
            .map(|i| material(&format!("M{i}"), [1, 2, 3], Some("t.jpg")))
            .collect();
        let erro = ler_com(&arquivo(&editor, &[]), &com_max_nos(3));
        assert_eq!(limite_de(erro), ("o número de materiais", 4, 3));
        // No limite, passa.
        let cena = ler_com(&arquivo(&editor[..3], &[]), &com_max_nos(3)).unwrap();
        assert_eq!((cena.materiais.len(), cena.texturas.len()), (3, 3));
    }

    // -- item 10 -----------------------------------------------------------------

    fn base_com_soltos_no_editor(soltos: &[u8]) -> Vec<u8> {
        let mut editor = painel("Lateral", [0.0; 3], 600.0, 400.0, 18.0);
        editor.extend_from_slice(soltos);
        bloco_de(
            PRINCIPAL,
            &[bloco(0x0002, &3u32.to_le_bytes()), bloco(EDITOR, &editor)],
        )
    }

    #[test]
    fn item10_bytes_soltos_no_fim_de_um_bloco_sao_ignorados_com_aviso() {
        let cena = ler_ok(&base_com_soltos_no_editor(&[0, 0]));
        assert_eq!(cena.nos.len(), 1);
        let avisos = avisos_com(&cena, "bytes soltos");
        assert_eq!(avisos.len(), 1, "{:?}", cena.avisos);
    }

    #[test]
    fn item10_bloco_maior_que_o_pai_continua_erro() {
        let mut editor = bloco(0x4999, &[1, 2, 3, 4]);
        editor[2..6].copy_from_slice(&1000u32.to_le_bytes());
        let bytes = bloco_de(PRINCIPAL, &[bloco(EDITOR, &editor)]);
        assert!(matches!(ler(&bytes), Err(Erro3ds::BlocoInvalido { .. })));
    }

    // -- item 11 -----------------------------------------------------------------

    #[test]
    fn item11_instancias_no_keyframer_geram_aviso_por_objeto() {
        let bytes = arquivo(
            &[
                painel("Prateleira", [0.0; 3], 600.0, 300.0, 18.0),
                painel("Porta", [0.0; 3], 600.0, 300.0, 18.0),
            ],
            &[bloco_de(
                KEYFRAMER,
                &[
                    no_animado("Prateleira", None, 0, 0xFFFF),
                    no_animado("Prateleira", Some("Prateleira01"), 1, 0xFFFF),
                    no_animado("Prateleira", Some("Prateleira02"), 2, 0xFFFF),
                    no_animado("Porta", None, 3, 0xFFFF),
                ],
            )],
        );
        let cena = ler_ok(&bytes);
        let avisos = avisos_com(&cena, "vezes no arquivo");
        assert_eq!(
            avisos,
            vec![
                "O objeto \"Prateleira\" aparece 3 vezes no arquivo (cópias), mas só uma foi \
                 lida; a lista de peças pode estar incompleta."
                    .to_string()
            ]
        );
    }

    // -- item 12 -----------------------------------------------------------------

    #[test]
    fn item12_material_de_face_inexistente_deixa_as_faces_sem_material() {
        let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
        let bytes = arquivo(
            &[
                material("Real", [1, 2, 3], None),
                objeto(
                    "Lateral",
                    &[malha(&[
                        vertices(&v),
                        faces(
                            &f,
                            &[
                                material_das_faces("Sumiu", &[0, 1]),
                                material_das_faces("Real", &[2]),
                                material_das_faces("Outro", &[3]),
                            ],
                        ),
                    ])],
                ),
            ],
            &[],
        );
        let cena = ler_ok(&bytes);
        let t = &cena.malhas[0].triangulos;
        assert_eq!(t[0].material, None);
        assert_eq!(t[1].material, None);
        assert_eq!(t[2].material, Some(0));
        assert_eq!(t[3].material, None);
        let avisos = avisos_com(&cena, "não existem");
        assert_eq!(avisos.len(), 1, "{:?}", cena.avisos);
        assert!(avisos[0].contains('2'), "{}", avisos[0]);
    }

    #[test]
    fn item12_indice_de_face_fora_do_intervalo_no_material_e_ignorado() {
        let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
        let bytes = arquivo(
            &[
                material("M", [1, 2, 3], None),
                objeto(
                    "Lateral",
                    &[malha(&[
                        vertices(&v),
                        faces(&f, &[material_das_faces("M", &[0, 12, 40])]),
                    ])],
                ),
            ],
            &[],
        );
        let cena = ler_ok(&bytes);
        let t = &cena.malhas[0].triangulos;
        assert_eq!(t[0].material, Some(0));
        assert!(t[1..].iter().all(|t| t.material.is_none()));
        let avisos = avisos_com(&cena, "faces que não existem");
        assert_eq!(avisos.len(), 1, "{:?}", cena.avisos);
        assert!(avisos[0].contains('2'), "{}", avisos[0]);
    }

    #[test]
    fn item12_indice_de_vertice_fora_do_intervalo_continua_erro() {
        let (v, _) = caixa([0.0; 3], 600.0, 400.0, 18.0);
        let bytes = arquivo(
            &[objeto(
                "P",
                &[malha(&[vertices(&v), faces(&[[0, 1, 8]], &[])])],
            )],
            &[],
        );
        assert!(matches!(ler(&bytes), Err(Erro3ds::IndiceInvalido { .. })));
    }
}

mod collada {
    use super::collada_comum::*;
    use importador::cena::ErroCena;
    use std::time::{Duration, Instant};

    /// 2 s em release; em debug (cerca de 10 vezes mais lento) 20 s, o que ainda
    /// separa com folga o tempo linear do quadrático de antes (minutos).
    fn limite_de_tempo() -> Duration {
        Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 2 })
    }

    fn avisos_com(cena: &Cena, trecho: &str) -> Vec<String> {
        cena.avisos
            .iter()
            .filter(|a| a.contains(trecho))
            .cloned()
            .collect()
    }

    fn com_max_nos(maximo: usize) -> Opcoes {
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_nos = maximo;
        opcoes
    }

    fn limite_de(erro: Result<Cena, ErroCollada>) -> (&'static str, u64, u64) {
        match erro {
            Err(ErroCollada::Cena(ErroCena::LimiteExcedido {
                limite,
                valor,
                maximo,
            })) => (limite, valor, maximo),
            outro => panic!("esperava LimiteExcedido: {:?}", outro.map(|c| c.nos.len())),
        }
    }

    const EFEITO_COR: &str = "<library_effects><effect id=\"fx\"><profile_COMMON>\
        <technique sid=\"c\"><lambert><diffuse><color>1 0 0 1</color></diffuse></lambert>\
        </technique></profile_COMMON></effect></library_effects>\
        <library_materials><material id=\"mat\"><instance_effect url=\"#fx\"/></material>\
        </library_materials>";

    // -- item 2 ------------------------------------------------------------------

    /// Documento com `n` primitivas, cada uma com um símbolo de material diferente, todas
    /// ligadas por `instance_material`.
    fn muitos_simbolos(n: usize) -> String {
        let mut prims = String::new();
        let mut ligacoes = String::new();
        for i in 0..n {
            prims.push_str(&format!(
                "<triangles material=\"m{i}\" count=\"1\">{}<p>0 1 2</p></triangles>",
                entrada_vertex()
            ));
            ligacoes.push_str(&format!(
                "<instance_material symbol=\"m{i}\" target=\"#mat\"/>"
            ));
        }
        let geo = geometria_livre(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], &prims);
        let no = format!(
            "<node id=\"n\"><instance_geometry url=\"#g\"><bind_material><technique_common>\
             {ligacoes}</technique_common></bind_material></instance_geometry></node>"
        );
        documento(
            ASSET_MM,
            &format!(
                "{EFEITO_COR}<library_geometries>{geo}</library_geometries>{}",
                cena_com(&no)
            ),
        )
    }

    #[test]
    fn item2_oitenta_mil_simbolos_de_material_em_tempo_linear() {
        let n = 80_000;
        let xml = muitos_simbolos(n);
        let inicio = Instant::now();
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_nos = 200_000;
        let cena = ler_com(&xml, &opcoes).unwrap();
        let tempo = inicio.elapsed();
        assert_eq!(cena.malhas[0].triangulos.len(), n);
        // Um único material (todos os símbolos apontam para `mat`).
        assert_eq!(cena.materiais.len(), 1);
        assert!(tempo < limite_de_tempo(), "levou {tempo:?}");
    }

    // -- item 3 -----------------------------------------------------------------

    #[test]
    fn item3_float_array_grande_nao_e_relido_por_cada_fonte() {
        let numeros = 2_000_000usize;
        let fontes = 2000usize;
        let arranjo = "0 ".repeat(numeros);
        let mut src = format!(
            "<source id=\"base\"><float_array id=\"A\" count=\"{numeros}\">{arranjo}</float_array>\
             <technique_common><accessor source=\"#A\" count=\"3\" stride=\"3\"/>\
             </technique_common></source>"
        );
        let mut prims = String::new();
        for i in 0..fontes {
            src.push_str(&format!(
                "<source id=\"s{i}\"><technique_common>\
                 <accessor source=\"#A\" count=\"3\" stride=\"2\"/></technique_common></source>"
            ));
            prims.push_str(&format!(
                "<triangles count=\"1\"><input semantic=\"VERTEX\" source=\"#v\" offset=\"0\"/>\
                 <input semantic=\"TEXCOORD\" source=\"#s{i}\" offset=\"0\"/>\
                 <p>0 1 2</p></triangles>"
            ));
        }
        let geo = format!(
            "<geometry id=\"g\"><mesh>{src}<vertices id=\"v\">\
             <input semantic=\"POSITION\" source=\"#base\"/></vertices>{prims}</mesh></geometry>"
        );
        let xml = documento_geometria(&geo);
        let inicio = Instant::now();
        let cena = ler_ok(&xml);
        let tempo = inicio.elapsed();
        assert_eq!(cena.malhas[0].triangulos.len(), fontes);
        assert!(tempo < limite_de_tempo(), "levou {tempo:?}");
    }

    #[test]
    fn item3_count_do_float_array_e_conferido_mesmo_com_cache() {
        let geo = "<geometry id=\"g\"><mesh>\
            <source id=\"base\"><float_array id=\"A\" count=\"9\">0 0 0 1 0 0 0 1 0 0</float_array>\
            <technique_common><accessor source=\"#A\" count=\"3\" stride=\"3\"/>\
            </technique_common></source>\
            <vertices id=\"v\"><input semantic=\"POSITION\" source=\"#base\"/></vertices>\
            <triangles count=\"1\"><input semantic=\"VERTEX\" source=\"#v\" offset=\"0\"/>\
            <p>0 1 2</p></triangles></mesh></geometry>";
        match ler(&documento_geometria(geo)) {
            Err(ErroCollada::DadoInvalido { motivo, .. }) => {
                assert!(motivo.contains("float_array"), "{motivo}")
            }
            outro => panic!("{:?}", outro.map(|_| ())),
        }
    }

    // -- item 5 ------------------------------------------------------------------

    #[test]
    fn item5_numero_de_materiais_e_limitado_por_max_nos() {
        // Símbolos sem ligação viram um material cada.
        let mut prims = String::new();
        for i in 0..4 {
            prims.push_str(&format!(
                "<triangles material=\"s{i}\" count=\"1\">{}<p>0 1 2</p></triangles>",
                entrada_vertex()
            ));
        }
        let geo = geometria_livre(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], &prims);
        let xml = documento_geometria(&geo);
        let erro = ler_com(&xml, &com_max_nos(3));
        assert_eq!(limite_de(erro), ("o número de materiais", 4, 3));
        let cena = ler_com(&xml, &com_max_nos(4)).unwrap();
        assert_eq!(cena.materiais.len(), 4);
    }

    // -- item 6 ------------------------------------------------------------------

    #[test]
    fn item6_sem_unit_vale_um_metro_e_nao_e_informada() {
        let xml = documento(
            "<up_axis>Y_UP</up_axis>",
            &format!(
                "<library_geometries>{}</library_geometries>{}",
                geometria(
                    "p",
                    &[([0.0; 3], [0.6, 0.4, 0.018])],
                    Primitiva::Triangulos,
                    None
                ),
                cena_com("<node id=\"n\"><instance_geometry url=\"#p\"/></node>")
            ),
        );
        // A unidade padrão das opções (10 mm) não vale para o Collada.
        let opcoes = Opcoes {
            mm_por_unidade_padrao: 10.0,
            ..Opcoes::default()
        };
        let cena = ler_com(&xml, &opcoes).unwrap();
        assert_eq!(cena.mm_por_unidade, 1000.0);
        assert!(!cena.unidade_informada);
        let c = cena.nos[0].candidata.as_ref().unwrap();
        assert!(quase(c.comprimento_mm, 600.0), "{}", c.comprimento_mm);
        assert!(quase(c.espessura_mm, 18.0), "{}", c.espessura_mm);
    }

    // -- item 9 ------------------------------------------------------------------

    /// Geometria `g` com dois TEXCOORD (set 0: U ao longo de Y; set 1: U ao longo de X),
    /// material de símbolo `M`.
    fn geometria_dois_sets() -> String {
        let pos = [0.0, 0.0, 0.0, 600.0, 0.0, 0.0, 600.0, 400.0, 0.0];
        let uv0 = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let uv1 = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0];
        format!(
            "<geometry id=\"g\"><mesh>{}{}{}\
             <vertices id=\"g-vert\"><input semantic=\"POSITION\" source=\"#g-pos\"/></vertices>\
             <triangles material=\"M\" count=\"1\">\
             <input semantic=\"VERTEX\" source=\"#g-vert\" offset=\"0\"/>\
             <input semantic=\"TEXCOORD\" source=\"#uv0\" offset=\"0\" set=\"0\"/>\
             <input semantic=\"TEXCOORD\" source=\"#uv1\" offset=\"0\" set=\"1\"/>\
             <p>0 1 2</p></triangles></mesh></geometry>",
            fonte("g-pos", &pos, 3, &["X", "Y", "Z"]),
            fonte("uv0", &uv0, 2, &["S", "T"]),
            fonte("uv1", &uv1, 2, &["S", "T"]),
        )
    }

    /// Documento com a geometria dos dois sets, uma textura que pede `UV2` e a ligação
    /// `ligacao` dentro do `instance_material`.
    fn documento_dois_sets(ligacao: &str) -> String {
        let libs = "<library_images><image id=\"img\"><init_from>madeira.jpg</init_from></image>\
            </library_images>\
            <library_effects><effect id=\"fx\"><profile_COMMON>\
            <newparam sid=\"surf\"><surface type=\"2D\"><init_from>img</init_from></surface>\
            </newparam>\
            <newparam sid=\"samp\"><sampler2D><source>surf</source></sampler2D></newparam>\
            <technique sid=\"common\"><lambert><diffuse>\
            <texture texture=\"samp\" texcoord=\"UV2\"/></diffuse></lambert></technique>\
            </profile_COMMON></effect></library_effects>\
            <library_materials><material id=\"mat\"><instance_effect url=\"#fx\"/></material>\
            </library_materials>";
        let no = format!(
            "<node id=\"n\"><instance_geometry url=\"#g\"><bind_material><technique_common>\
             <instance_material symbol=\"M\" target=\"#mat\">{ligacao}</instance_material>\
             </technique_common></bind_material></instance_geometry></node>"
        );
        documento(
            ASSET_MM,
            &format!(
                "{libs}<library_geometries>{}</library_geometries>{}",
                geometria_dois_sets(),
                cena_com(&no)
            ),
        )
    }

    #[test]
    fn item9_textura_usa_o_set_dado_por_bind_vertex_input() {
        let xml = documento_dois_sets(
            "<bind_vertex_input semantic=\"UV2\" input_semantic=\"TEXCOORD\" input_set=\"1\"/>",
        );
        let cena = ler_ok(&xml);
        assert_eq!(
            cena.malhas[0].triangulos[0].uvs,
            Some([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]),
            "devia usar o set 1"
        );
        // E o set 0, se é o que a ligação pede.
        let xml = documento_dois_sets(
            "<bind_vertex_input semantic=\"UV2\" input_semantic=\"TEXCOORD\" input_set=\"0\"/>",
        );
        let cena = ler_ok(&xml);
        assert_eq!(
            cena.malhas[0].triangulos[0].uvs,
            Some([[0.0, 1.0], [0.0, 0.0], [1.0, 0.0]])
        );
    }

    #[test]
    fn item9_varios_texcoord_sem_resolucao_ficam_sem_uvs_com_aviso_agregado() {
        for ligacao in [
            "",
            // Semântica diferente da que a textura pede, ou não é TEXCOORD.
            "<bind_vertex_input semantic=\"OUTRO\" input_semantic=\"TEXCOORD\" input_set=\"1\"/>",
            "<bind_vertex_input semantic=\"UV2\" input_semantic=\"COLOR\" input_set=\"1\"/>",
        ] {
            let cena = ler_ok(&documento_dois_sets(ligacao));
            assert_eq!(cena.malhas[0].triangulos[0].uvs, None, "{ligacao}");
            let avisos = avisos_com(&cena, "TEXCOORD");
            assert_eq!(avisos.len(), 1, "{ligacao}: {:?}", cena.avisos);
        }
    }

    // -- item 12 -----------------------------------------------------------------

    #[test]
    fn item12_poligono_com_menos_de_tres_vertices_e_pulado_com_aviso_agregado() {
        let pos = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let geo = geometria_livre(
            &pos,
            &format!(
                "<polylist count=\"4\">{}<vcount>3 2 0 1</vcount><p>0 1 2 0 1 2</p></polylist>\
                 <polygons count=\"1\">{}<p>0 1</p><p>0 1 2</p></polygons>",
                entrada_vertex(),
                entrada_vertex()
            ),
        );
        let cena = ler_ok(&documento_geometria(&geo));
        assert_eq!(cena.malhas[0].triangulos.len(), 2);
        let avisos = avisos_com(&cena, "menos de 3 vértices");
        assert_eq!(avisos.len(), 1, "{:?}", cena.avisos);
        assert!(avisos[0].contains('4'), "{}", avisos[0]);
    }

    #[test]
    fn item12_indice_de_vertice_fora_do_intervalo_continua_erro() {
        let geo = geometria_livre(
            &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            &format!(
                "<polygons count=\"1\">{}<p>0 9</p></polygons>",
                entrada_vertex()
            ),
        );
        // Com menos de 3 vértices o polígono é pulado: o índice nem é lido.
        assert!(ler(&documento_geometria(&geo)).is_ok());
        let geo = geometria_livre(
            &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            &format!(
                "<polygons count=\"1\">{}<p>0 1 9</p></polygons>",
                entrada_vertex()
            ),
        );
        assert!(matches!(
            ler(&documento_geometria(&geo)),
            Err(ErroCollada::IndiceForaDoIntervalo { indice: 9, .. })
        ));
    }

    // -- item 13 -----------------------------------------------------------------

    fn xml_latin1(codificacao: &str) -> Vec<u8> {
        let mut bytes = format!(
            "<?xml version=\"1.0\" encoding=\"{codificacao}\"?><COLLADA><asset>\
             <unit meter=\"0.001\"/></asset><library_visual_scenes><visual_scene id=\"s\">\
             <node name=\"Prateleira A"
        )
        .into_bytes();
        bytes.extend([0xE7, 0xE3, 0xFA]); // "çãú" em Latin-1
        bytes.extend(b"o\"/></visual_scene></library_visual_scenes></COLLADA>");
        bytes
    }

    fn ler_bytes(bytes: &[u8]) -> Result<Cena, ErroCollada> {
        importador::collada::ler_collada(
            bytes,
            &importador::recursos::SemRecursos,
            &Opcoes::default(),
        )
    }

    #[test]
    fn item13_latin1_declarado_e_decodificado_byte_a_byte() {
        for nome in [
            "ISO-8859-1",
            "iso-8859-1",
            "latin1",
            "Latin1",
            "windows-1252",
            "Windows-1252",
        ] {
            let cena = ler_bytes(&xml_latin1(nome)).unwrap_or_else(|e| panic!("{nome}: {e}"));
            assert_eq!(
                cena.nos[0].nome.as_deref(),
                Some("Prateleira Açãúo"),
                "{nome}"
            );
        }
    }

    #[test]
    fn item13_outras_codificacoes_continuam_erro_claro() {
        for nome in ["ISO-8859-15", "Shift_JIS", "UTF-16"] {
            match ler_bytes(&xml_latin1(nome)) {
                Err(ErroCollada::CodificacaoNaoSuportada(_)) => {}
                outro => panic!("{nome}: {:?}", outro.map(|_| ())),
            }
        }
    }

    // -- item 14 -----------------------------------------------------------------

    #[test]
    fn item14_param_sem_nome_e_param_fora_de_ordem_respeitam_a_posicao() {
        // Posições: stride 4 com [pular, X, Y, Z]. UVs: stride 3 com [T, S, pular].
        let pos = "<source id=\"g-pos\"><float_array id=\"pa\" count=\"12\">\
            9 0 0 0  9 600 0 0  9 600 400 0</float_array><technique_common>\
            <accessor source=\"#pa\" count=\"3\" stride=\"4\"><param type=\"float\"/>\
            <param name=\"X\" type=\"float\"/><param name=\"Y\" type=\"float\"/>\
            <param name=\"Z\" type=\"float\"/></accessor></technique_common></source>";
        let uv = "<source id=\"g-uv\"><float_array id=\"ua\" count=\"9\">\
            0.25 0.75 7  0.5 0.75 7  0.5 1 7</float_array><technique_common>\
            <accessor source=\"#ua\" count=\"3\" stride=\"3\"><param name=\"T\" type=\"float\"/>\
            <param name=\"S\" type=\"float\"/><param type=\"float\"/></accessor>\
            </technique_common></source>";
        let geo = format!(
            "<geometry id=\"g\"><mesh>{pos}{uv}\
             <vertices id=\"g-vert\"><input semantic=\"POSITION\" source=\"#g-pos\"/></vertices>\
             <triangles material=\"M\" count=\"1\">{}\
             <input semantic=\"TEXCOORD\" source=\"#g-uv\" offset=\"0\"/>\
             <p>0 1 2</p></triangles></mesh></geometry>",
            entrada_vertex()
        );
        let libs = "<library_images><image id=\"img\"><init_from>a.jpg</init_from></image>\
            </library_images><library_effects><effect id=\"fx\"><profile_COMMON>\
            <technique sid=\"c\"><lambert><diffuse><texture texture=\"img\" texcoord=\"UV\"/>\
            </diffuse></lambert></technique></profile_COMMON></effect></library_effects>\
            <library_materials><material id=\"mat\"><instance_effect url=\"#fx\"/></material>\
            </library_materials>";
        let no = "<node id=\"n\"><instance_geometry url=\"#g\"><bind_material>\
            <technique_common><instance_material symbol=\"M\" target=\"#mat\"/>\
            </technique_common></bind_material></instance_geometry></node>";
        let xml = documento(
            ASSET_MM,
            &format!(
                "{libs}<library_geometries>{geo}</library_geometries>{}",
                cena_com(no)
            ),
        );
        let cena = ler_ok(&xml);
        let t = &cena.malhas[0].triangulos[0];
        assert_eq!(
            t.posicoes,
            [[0.0, 0.0, 0.0], [600.0, 0.0, 0.0], [600.0, 400.0, 0.0]]
        );
        // (T, S) no arquivo: o UV lido é (S, T), com `v` invertido (a origem da textura em cima).
        assert_eq!(t.uvs, Some([[0.75, 0.75], [0.75, 0.5], [1.0, 0.5]]));
    }

    #[test]
    fn item14_efeito_compartilhado_e_lido_uma_vez() {
        // Dois materiais com o mesmo efeito, que cita uma imagem inexistente: o aviso da
        // imagem aparece uma vez só (o efeito não é relido por material).
        let libs = "<library_effects><effect id=\"fx\"><profile_COMMON><technique sid=\"c\">\
            <lambert><diffuse><texture texture=\"nada\" texcoord=\"UV\"/></diffuse></lambert>\
            </technique></profile_COMMON></effect></library_effects>\
            <library_materials>\
            <material id=\"m1\"><instance_effect url=\"#fx\"/></material>\
            <material id=\"m2\"><instance_effect url=\"#fx\"/></material></library_materials>";
        let prims = format!(
            "<triangles material=\"a\" count=\"1\">{0}<p>0 1 2</p></triangles>\
             <triangles material=\"b\" count=\"1\">{0}<p>0 1 2</p></triangles>",
            entrada_vertex()
        );
        let geo = geometria_livre(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], &prims);
        let no = "<node id=\"n\"><instance_geometry url=\"#g\"><bind_material>\
            <technique_common><instance_material symbol=\"a\" target=\"#m1\"/>\
            <instance_material symbol=\"b\" target=\"#m2\"/></technique_common>\
            </bind_material></instance_geometry></node>";
        let xml = documento(
            ASSET_MM,
            &format!(
                "{libs}<library_geometries>{geo}</library_geometries>{}",
                cena_com(no)
            ),
        );
        let cena = ler_ok(&xml);
        assert_eq!(cena.materiais.len(), 2);
        let avisos = avisos_com(&cena, "não foi encontrada");
        assert_eq!(avisos.len(), 1, "{:?}", cena.avisos);
    }

    // -- item 15 -----------------------------------------------------------------

    #[test]
    fn item15_teto_de_trabalho_de_triangulacao_e_de_200_milhoes() {
        // 24 polígonos de 3000 vértices iguais (degenerados, então baratos): 24 x 3000² =
        // 216 milhões, acima de 200 milhões e abaixo dos 2 bilhões de antes.
        let vcount = vec!["3000"; 24].join(" ");
        let p = "0 ".repeat(3000 * 24);
        let geo = geometria_livre(
            &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            &format!(
                "<polylist count=\"24\">{}<vcount>{vcount}</vcount><p>{p}</p></polylist>",
                entrada_vertex()
            ),
        );
        match ler(&documento_geometria(&geo)) {
            Err(ErroCollada::Cena(ErroCena::LimiteExcedido { limite, maximo, .. })) => {
                assert_eq!(limite, "o trabalho de triangulação dos polígonos");
                assert_eq!(maximo, 200_000_000);
            }
            outro => panic!("{:?}", outro.map(|_| ())),
        }
    }
}
