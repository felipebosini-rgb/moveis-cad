//! Materiais e texturas do Collada: ligação por instância, cor, textura (1.4 e 1.5),
//! coordenadas de textura (UV) e erros.

mod collada_comum;
use collada_comum::*;

/// Uma geometria `g` com um retângulo 600x400 no plano XY (dois triângulos), material
/// de símbolo `simbolo` e coordenadas de textura (conjunto 0, de 0 a 1) no input
/// TEXCOORD do próprio `p` (offset 1).
fn retangulo_com_uv(simbolo: &str) -> String {
    let pos = [
        0.0, 0.0, 0.0, 600.0, 0.0, 0.0, 600.0, 400.0, 0.0, 0.0, 400.0, 0.0,
    ];
    let uv = fonte(
        "g-uv",
        &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0],
        2,
        &["S", "T"],
    );
    geometria_livre(
        &pos,
        &format!(
            "<triangles material=\"{simbolo}\" count=\"2\">{}\
             <input semantic=\"TEXCOORD\" source=\"#g-uv\" offset=\"1\" set=\"0\"/>\
             <p>0 0 1 1 2 2  0 0 2 2 3 3</p></triangles>",
            entrada_vertex()
        ),
    )
    .replace("<mesh>", &format!("<mesh>{uv}"))
}

fn instancia(simbolo_para_material: &[(&str, &str)]) -> String {
    let materiais: String = simbolo_para_material
        .iter()
        .map(|(s, m)| format!("<instance_material symbol=\"{s}\" target=\"#{m}\"/>"))
        .collect();
    format!(
        "<instance_geometry url=\"#g\"><bind_material><technique_common>{materiais}\
         </technique_common></bind_material></instance_geometry>"
    )
}

fn efeito_cor(id: &str, sombreador: &str, cor: &str) -> String {
    format!(
        "<effect id=\"{id}\"><profile_COMMON><technique sid=\"common\"><{sombreador}>\
         <diffuse><color>{cor}</color></diffuse></{sombreador}></technique></profile_COMMON>\
         </effect>"
    )
}

fn material(id: &str, nome: &str, efeito: &str) -> String {
    format!("<material id=\"{id}\" name=\"{nome}\"><instance_effect url=\"#{efeito}\"/></material>")
}

fn documento_com(geometria: &str, bibliotecas: &str, no: &str) -> String {
    documento(
        ASSET_MM,
        &format!(
            "<library_geometries>{geometria}</library_geometries>{bibliotecas}{}",
            cena_com(no)
        ),
    )
}

/// Efeito 1.4 com textura: surface -> sampler2D -> texture.
fn efeito_textura_14(id: &str, imagem: &str, extra_na_textura: &str) -> String {
    format!(
        "<effect id=\"{id}\"><profile_COMMON>\
         <newparam sid=\"surf\"><surface type=\"2D\"><init_from>{imagem}</init_from></surface></newparam>\
         <newparam sid=\"samp\"><sampler2D><source>surf</source></sampler2D></newparam>\
         <technique sid=\"common\"><phong><diffuse>\
         <texture texture=\"samp\" texcoord=\"UVSET0\">{extra_na_textura}</texture>\
         </diffuse></phong></technique></profile_COMMON></effect>"
    )
}

#[test]
fn material_com_cor_ligado_pelo_simbolo() {
    let xml = documento_com(
        &retangulo_com_uv("simb"),
        &format!(
            "<library_effects>{}</library_effects><library_materials>{}</library_materials>",
            efeito_cor("ef", "lambert", "0.8 0.6 0.4 1"),
            material("mat", "Cinza", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("simb", "mat")])),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.materiais.len(), 1);
    let m = &cena.materiais[0];
    assert_eq!(m.nome.as_deref(), Some("Cinza"));
    assert_eq!(m.cor_base, [0.8, 0.6, 0.4, 1.0]);
    assert_eq!(m.textura_cor_base, None);
    assert!(cena.texturas.is_empty());
    let triangulos = &cena.malhas[0].triangulos;
    assert!(triangulos.iter().all(|t| t.material == Some(0)));
    // Sem textura: sem UV.
    assert!(triangulos.iter().all(|t| t.uvs.is_none()));
}

#[test]
fn cor_com_tres_numeros_tem_alfa_um_e_todos_os_sombreadores_valem() {
    for sombreador in ["phong", "lambert", "blinn", "constant"] {
        let xml = documento_com(
            &retangulo_com_uv("simb"),
            &format!(
                "<library_effects>{}</library_effects><library_materials>{}</library_materials>",
                efeito_cor("ef", sombreador, "0.1 0.2 0.3"),
                material("mat", "M", "ef")
            ),
            &format!("<node>{}</node>", instancia(&[("simb", "mat")])),
        );
        let cena = ler_ok(&xml);
        assert_eq!(
            cena.materiais[0].cor_base,
            [0.1, 0.2, 0.3, 1.0],
            "{sombreador}"
        );
    }
}

#[test]
fn transparencia_nao_e_lida() {
    let efeito = "<effect id=\"ef\"><profile_COMMON><technique sid=\"c\"><phong>\
        <diffuse><color>0.5 0.5 0.5 1</color></diffuse>\
        <transparent opaque=\"A_ONE\"><color>1 1 1 0.2</color></transparent>\
        <transparency><float>0.2</float></transparency></phong></technique></profile_COMMON></effect>";
    let xml = documento_com(
        &retangulo_com_uv("simb"),
        &format!(
            "<library_effects>{efeito}</library_effects><library_materials>{}</library_materials>",
            material("mat", "M", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("simb", "mat")])),
    );
    assert_eq!(ler_ok(&xml).materiais[0].cor_base, [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn simbolo_sem_ligacao_vira_material_so_com_o_nome() {
    let xml = documento_com(
        &retangulo_com_uv("sem-ligacao"),
        "",
        "<node><instance_geometry url=\"#g\"/></node>",
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.materiais.len(), 1);
    assert_eq!(cena.materiais[0].nome.as_deref(), Some("sem-ligacao"));
    assert_eq!(cena.materiais[0].cor_base, [1.0; 4]);
    assert!(
        cena.malhas[0]
            .triangulos
            .iter()
            .all(|t| t.material == Some(0))
    );
}

#[test]
fn primitiva_sem_atributo_material_fica_sem_material() {
    let cena = ler_ok(&documento_painel(100.0, 100.0, 10.0, Primitiva::Triangulos));
    assert!(cena.materiais.is_empty());
    assert!(
        cena.malhas[0]
            .triangulos
            .iter()
            .all(|t| t.material.is_none())
    );
}

#[test]
fn textura_1_4_com_surface_e_sampler_da_veio() {
    let xml = documento_com(
        &retangulo_com_uv("simb"),
        &format!(
            "<library_images><image id=\"img\" name=\"Carvalho\">\
             <init_from>fotos/madeira%20carvalho.jpg</init_from></image></library_images>\
             <library_effects>{}</library_effects><library_materials>{}</library_materials>",
            efeito_textura_14("ef", "img", ""),
            material("mat", "Madeira", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("simb", "mat")])),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].nome.as_deref(), Some("Carvalho"));
    assert_eq!(
        cena.texturas[0].arquivo.as_deref(),
        Some("fotos/madeira%20carvalho.jpg")
    );
    assert_eq!(cena.materiais[0].textura_cor_base, Some(0));
    assert_eq!(cena.materiais[0].cor_base, [1.0; 4]);
    // O Collada põe a origem da textura embaixo; a cena a quer em cima (v invertido).
    let t = &cena.malhas[0].triangulos;
    assert_eq!(t[0].uvs, Some([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]));
    assert_eq!(t[1].uvs, Some([[0.0, 1.0], [1.0, 0.0], [0.0, 0.0]]));
}

#[test]
fn textura_1_5_com_instance_image_e_init_from_ref() {
    let efeito = "<effect id=\"ef\"><profile_COMMON>\
        <newparam sid=\"samp\"><sampler2D><instance_image url=\"#img\"/></sampler2D></newparam>\
        <technique sid=\"common\"><lambert><diffuse><texture texture=\"samp\" texcoord=\"UV\"/>\
        </diffuse></lambert></technique></profile_COMMON></effect>";
    let xml = documento_com(
        &retangulo_com_uv("simb"),
        &format!(
            "<library_images><image id=\"img\"><init_from><ref>mdf.png</ref></init_from></image>\
             </library_images><library_effects>{efeito}</library_effects>\
             <library_materials>{}</library_materials>",
            material("mat", "MDF", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("simb", "mat")])),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.texturas[0].arquivo.as_deref(), Some("mdf.png"));
    assert_eq!(cena.texturas[0].nome.as_deref(), Some("img"));
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
}

#[test]
fn texture_apontando_direto_para_a_imagem_tambem_vale() {
    let efeito = "<effect id=\"ef\"><profile_COMMON><technique sid=\"c\"><phong><diffuse>\
        <texture texture=\"img\" texcoord=\"UV\"/></diffuse></phong></technique>\
        </profile_COMMON></effect>";
    let xml = documento_com(
        &retangulo_com_uv("simb"),
        &format!(
            "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
             </library_images><library_effects>{efeito}</library_effects>\
             <library_materials>{}</library_materials>",
            material("mat", "M", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("simb", "mat")])),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.texturas[0].arquivo.as_deref(), Some("a.png"));
}

#[test]
fn duas_texturas_da_mesma_imagem_viram_uma_so() {
    let xml = documento_com(
        &geometria(
            "g",
            &[([0.0; 3], [100.0, 100.0, 10.0])],
            Primitiva::Triangulos,
            Some("s"),
        ),
        &format!(
            "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
             </library_images><library_effects>{}{}</library_effects>\
             <library_materials>{}{}</library_materials>",
            efeito_textura_14("e1", "img", ""),
            efeito_textura_14("e2", "img", ""),
            material("m1", "M1", "e1"),
            material("m2", "M2", "e2"),
        ),
        &format!(
            "<node>{}</node><node>{}</node>",
            instancia(&[("s", "m1")]),
            instancia(&[("s", "m2")])
        ),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.materiais.len(), 2);
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.materiais[1].textura_cor_base, Some(0));
}

#[test]
fn texcoord_escolhido_pelo_bind_vertex_input_pode_vir_dentro_de_vertices() {
    // Dois conjuntos: o de set 1 (listado primeiro, valores 0.5) e o de set 0, dentro de
    // `vertices` (valores diferentes por vértice). A textura pede `UVSET0`, que a
    // instância liga ao set 0.
    let pos = [0.0, 0.0, 0.0, 600.0, 0.0, 0.0, 600.0, 400.0, 0.0];
    let uv1 = fonte("g-uv1", &[0.5, 0.5, 0.5, 0.5, 0.5, 0.5], 2, &["S", "T"]);
    let uv0 = fonte("g-uv0", &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0], 2, &["S", "T"]);
    let geom = format!(
        "<geometry id=\"g\"><mesh>{}{uv1}{uv0}<vertices id=\"g-vert\">\
         <input semantic=\"POSITION\" source=\"#g-pos\"/>\
         <input semantic=\"TEXCOORD\" source=\"#g-uv0\" set=\"0\"/></vertices>\
         <triangles material=\"s\" count=\"1\">{}\
         <input semantic=\"TEXCOORD\" source=\"#g-uv1\" offset=\"1\" set=\"1\"/>\
         <p>0 0 1 1 2 2</p></triangles></mesh></geometry>",
        fonte("g-pos", &pos, 3, &["X", "Y", "Z"]),
        entrada_vertex()
    );
    let xml = documento_com(
        &geom,
        &format!(
            "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
             </library_images><library_effects>{}</library_effects>\
             <library_materials>{}</library_materials>",
            efeito_textura_14("ef", "img", ""),
            material("mat", "M", "ef")
        ),
        "<node><instance_geometry url=\"#g\"><bind_material><technique_common>\
         <instance_material symbol=\"s\" target=\"#mat\">\
         <bind_vertex_input semantic=\"UVSET0\" input_semantic=\"TEXCOORD\" input_set=\"0\"/>\
         </instance_material></technique_common></bind_material></instance_geometry></node>",
    );
    let cena = ler_ok(&xml);
    assert_eq!(
        cena.malhas[0].triangulos[0].uvs,
        Some([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]])
    );
}

#[test]
fn indice_de_uv_fora_do_intervalo_da_erro() {
    let xml = documento_com(
        &retangulo_com_uv("s").replace("0 0 1 1 2 2  0 0 2 2 3 3", "0 0 1 1 2 9"),
        "",
        "<node><instance_geometry url=\"#g\"/></node>",
    );
    assert!(matches!(
        ler_erro(&xml),
        ErroCollada::IndiceForaDoIntervalo {
            indice: 9,
            total: 4,
            ..
        }
    ));
}

#[test]
fn mesma_geometria_com_ligacoes_diferentes_vira_malhas_diferentes() {
    let xml = documento_com(
        &geometria(
            "g",
            &[([0.0; 3], [100.0, 100.0, 10.0])],
            Primitiva::Triangulos,
            Some("s"),
        ),
        &format!(
            "<library_effects>{}{}</library_effects><library_materials>{}{}</library_materials>",
            efeito_cor("e1", "phong", "1 0 0 1"),
            efeito_cor("e2", "phong", "0 0 1 1"),
            material("vermelho", "Vermelho", "e1"),
            material("azul", "Azul", "e2"),
        ),
        &format!(
            "<node>{}</node><node>{}</node><node>{}</node>",
            instancia(&[("s", "vermelho")]),
            instancia(&[("s", "azul")]),
            instancia(&[("s", "vermelho")])
        ),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.malhas.len(), 2);
    assert_eq!(cena.materiais.len(), 2);
    assert_eq!(cena.nos[0].malha, Some(0));
    assert_eq!(cena.nos[1].malha, Some(1));
    // Mesma ligação: reaproveita a malha.
    assert_eq!(cena.nos[2].malha, Some(0));
    assert_eq!(
        cena.materiais[cena.malhas[0].triangulos[0].material.unwrap()].cor_base[0],
        1.0
    );
    assert_eq!(
        cena.materiais[cena.malhas[1].triangulos[0].material.unwrap()].cor_base[2],
        1.0
    );
    // As duas medem o mesmo painel.
    for no in &cena.nos {
        assert!(quase(no.candidata.as_ref().unwrap().espessura_mm, 10.0));
    }
}

#[test]
fn a_mesma_instancia_com_e_sem_ligacao_sao_malhas_diferentes() {
    let xml = documento_com(
        &geometria(
            "g",
            &[([0.0; 3], [100.0, 100.0, 10.0])],
            Primitiva::Triangulos,
            Some("s"),
        ),
        &format!(
            "<library_effects>{}</library_effects><library_materials>{}</library_materials>",
            efeito_cor("e1", "phong", "1 0 0 1"),
            material("m", "Vermelho", "e1"),
        ),
        &format!(
            "<node>{}</node><node><instance_geometry url=\"#g\"/></node>",
            instancia(&[("s", "m")])
        ),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.malhas.len(), 2);
    assert_eq!(cena.materiais.len(), 2);
    assert_eq!(cena.materiais[1].nome.as_deref(), Some("s"));
}

#[test]
fn textura_com_rotacao_ou_escala_diferente_em_u_e_v_fica_sem_uv_com_aviso() {
    for extra in [
        "<extra><technique profile=\"MAYA\"><rotateUV>30</rotateUV></technique></extra>",
        "<extra><technique profile=\"MAYA\"><repeatU>2</repeatU><repeatV>1</repeatV></technique></extra>",
        "<extra><technique profile=\"MAYA\"><repeatU>-1</repeatU><repeatV>-1</repeatV></technique></extra>",
        "<extra><technique profile=\"MAYA\"><mirrorU>true</mirrorU></technique></extra>",
    ] {
        let xml = documento_com(
            &retangulo_com_uv("s"),
            &format!(
                "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
                 </library_images><library_effects>{}</library_effects>\
                 <library_materials>{}</library_materials>",
                efeito_textura_14("ef", "img", extra),
                material("mat", "M", "ef")
            ),
            &format!("<node>{}</node>", instancia(&[("s", "mat")])),
        );
        let cena = ler_ok_com_png(&xml);
        assert_eq!(cena.materiais[0].textura_cor_base, Some(0), "{extra}");
        assert!(
            cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()),
            "{extra}"
        );
        assert_eq!(cena.avisos.len(), 1, "{extra}: {:?}", cena.avisos);
    }
}

#[test]
fn textura_com_transformacao_neutra_mantem_o_uv() {
    let extra = "<extra><technique profile=\"MAYA\"><rotateUV>0</rotateUV>\
                 <repeatU>3</repeatU><repeatV>3</repeatV></technique></extra>";
    let xml = documento_com(
        &retangulo_com_uv("s"),
        &format!(
            "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
             </library_images><library_effects>{}</library_effects>\
             <library_materials>{}</library_materials>",
            efeito_textura_14("ef", "img", extra),
            material("mat", "M", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("s", "mat")])),
    );
    let cena = ler_ok_com_png(&xml);
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
    assert!(cena.avisos.is_empty());
}

#[test]
fn imagem_do_arquivo_vira_os_bytes_da_textura() {
    let xml = documento_com(
        &retangulo_com_uv("s"),
        &format!(
            "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
             </library_images><library_effects>{}</library_effects>\
             <library_materials>{}</library_materials>",
            efeito_textura_14("ef", "img", ""),
            material("mat", "M", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("s", "mat")])),
    );
    let cena = ler_ok_com_png(&xml);
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].bytes.as_deref(), Some(PNG_MINIMO));
    assert!(cena.avisos.is_empty());
}

#[test]
fn imagem_que_nao_e_png_nem_jpeg_fica_sem_bytes_com_aviso() {
    let xml = documento_com(
        &retangulo_com_uv("s"),
        &format!(
            "<library_images><image id=\"img\"><init_from>a.png</init_from></image>\
             </library_images><library_effects>{}</library_effects>\
             <library_materials>{}</library_materials>",
            efeito_textura_14("ef", "img", ""),
            material("mat", "M", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("s", "mat")])),
    );
    let recursos = importador::recursos::RecursosEmMemoria::novo().com("a.png", b"BM\x00\x00lixo");
    let cena = ler_collada(xml.as_bytes(), &recursos, &Opcoes::default()).unwrap();
    assert!(cena.texturas[0].bytes.is_none());
    assert_eq!(cena.materiais[0].textura_cor_base, Some(0));
    assert_eq!(cena.avisos.len(), 1);
    assert!(cena.avisos[0].contains("a.png") && cena.avisos[0].contains("PNG"));
}

#[test]
fn imagem_que_nao_existe_da_aviso_e_deixa_o_material_sem_textura() {
    let xml = documento_com(
        &retangulo_com_uv("s"),
        &format!(
            "<library_effects>{}</library_effects><library_materials>{}</library_materials>",
            efeito_textura_14("ef", "nao-existe", ""),
            material("mat", "M", "ef")
        ),
        &format!("<node>{}</node>", instancia(&[("s", "mat")])),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.materiais[0].textura_cor_base, None);
    assert!(cena.texturas.is_empty());
    assert_eq!(cena.avisos.len(), 1);
    assert!(
        cena.avisos[0].contains("não foi encontrada"),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn efeito_sem_profile_common_ou_sem_diffuse_da_material_branco() {
    let xml = documento_com(
        &retangulo_com_uv("s"),
        "<library_effects><effect id=\"ef\"/></library_effects>\
         <library_materials><material id=\"mat\"><instance_effect url=\"#ef\"/></material>\
         </library_materials>",
        &format!("<node>{}</node>", instancia(&[("s", "mat")])),
    );
    let cena = ler_ok(&xml);
    assert_eq!(cena.materiais[0].cor_base, [1.0; 4]);
    // Sem nome no material, vale o id.
    assert_eq!(cena.materiais[0].nome.as_deref(), Some("mat"));
}

// ----- erros -----

fn doc_ligacao(target: &str, bibliotecas: &str) -> String {
    documento_com(
        &retangulo_com_uv("s"),
        bibliotecas,
        &format!(
            "<node><instance_geometry url=\"#g\"><bind_material><technique_common>\
             <instance_material symbol=\"s\" target=\"{target}\"/>\
             </technique_common></bind_material></instance_geometry></node>"
        ),
    )
}

#[test]
fn material_inexistente_ou_externo_da_erro() {
    assert!(matches!(
        ler_erro(&doc_ligacao("#nao-existe", "")),
        ErroCollada::ReferenciaNaoEncontrada { .. }
    ));
    assert!(matches!(
        ler_erro(&doc_ligacao("outro.dae#mat", "")),
        ErroCollada::ReferenciaExterna { .. }
    ));
    let sem_target = doc_ligacao("", "").replace("target=\"\"", "");
    assert!(matches!(
        ler_erro(&sem_target),
        ErroCollada::DadoInvalido { .. }
    ));
}

#[test]
fn efeito_inexistente_ou_externo_da_erro() {
    let biblioteca = |url: &str| {
        format!(
            "<library_materials><material id=\"mat\"><instance_effect url=\"{url}\"/></material>\
             </library_materials>"
        )
    };
    assert!(matches!(
        ler_erro(&doc_ligacao("#mat", &biblioteca("#nada"))),
        ErroCollada::ReferenciaNaoEncontrada { .. }
    ));
    assert!(matches!(
        ler_erro(&doc_ligacao("#mat", &biblioteca("fx.dae#ef"))),
        ErroCollada::ReferenciaExterna { .. }
    ));
    let sem_efeito = "<library_materials><material id=\"mat\"/></library_materials>".to_string();
    assert!(matches!(
        ler_erro(&doc_ligacao("#mat", &sem_efeito)),
        ErroCollada::DadoInvalido { .. }
    ));
}

#[test]
fn cor_invalida_da_erro() {
    for cor in ["1 0", "1 0 0 1 1", "1 0 x 1", "1 0 NaN 1", ""] {
        let bibliotecas = format!(
            "<library_effects>{}</library_effects><library_materials>{}</library_materials>",
            efeito_cor("ef", "phong", cor),
            material("mat", "M", "ef")
        );
        let erro = ler_erro(&doc_ligacao("#mat", &bibliotecas));
        assert!(
            matches!(erro, ErroCollada::DadoInvalido { .. }),
            "{cor}: {erro:?}"
        );
    }
}
