# frozen_string_literal: true

require_relative 'test_helper'
require 'tmpdir'
require 'fileutils'
require 'sketchup.rb' # resolve para test/fakes/sketchup.rb
require 'furniture_cad_exporter/scene_reader'

class TestSceneReader < Minitest::Test
  include FurnitureCad::SketchupExporter

  IN_PER_MM = 1 / 25.4

  def setup
    @tmp = Dir.mktmpdir('reader_test')
  end

  def teardown
    FileUtils.remove_entry(@tmp)
  end

  def read(model)
    SceneReader.new(model, tmp_dir: @tmp).read
  end

  def triangles(mesh)
    mesh.primitives.inject(0) { |sum, p| sum + p.indices.size / 3 }
  end

  def red
    @red ||= Fakes.material('Vermelho', rgb: [255, 0, 0])
  end

  def blue
    @blue ||= Fakes.material('Azul', rgb: [0, 0, 255])
  end

  # Definição de caixa 100x200x300 mm com todas as faces com o material dado.
  def box_definition(name = 'Caixa', material: nil)
    Fakes.definition(name, Fakes.box_faces(100 * IN_PER_MM, 200 * IN_PER_MM, 300 * IN_PER_MM, material: material))
  end

  def test_componente_na_raiz_translado
    defn = box_definition
    inst = Fakes.instance(defn, transformation: Fakes.translation(100 * IN_PER_MM, 0, 0), name: 'Gaveta')
    scene = read(Fakes.model([inst]))

    assert_equal 1, scene.nodes.size
    assert_equal [0], scene.root_indices
    assert_equal 1, scene.meshes.size
    assert_equal 12, triangles(scene.meshes[0])
    node = scene.nodes[0]
    assert_equal 'Gaveta', node.name
    assert_floats_in_delta [0.1, 0.0, 0.0], node.matrix[12..14], 1e-9
    ex = node.extras
    assert_equal 'component', ex['kind']
    assert_equal 'Caixa', ex['definition_name']
    assert_equal 'Gaveta', ex['instance_name']
    assert_equal inst.persistent_id, ex['persistent_id']
    assert_equal 'Layer0', ex['tag']
    assert_floats_in_delta [100.0, 200.0, 300.0], ex['bbox_mm'], 1e-3
    refute ex.key?('dynamic_attributes')
  end

  def test_nome_do_no_cai_para_o_nome_da_definicao
    scene = read(Fakes.model([Fakes.instance(box_definition('Prateleira'))]))
    assert_equal 'Prateleira', scene.nodes[0].name
  end

  def test_grupo_tem_kind_group
    grp = Fakes.group(Fakes.box_faces(1, 1, 1))
    scene = read(Fakes.model([grp]))
    assert_equal 'group', scene.nodes[0].extras['kind']
  end

  def test_geometria_convertida_para_gltf
    face = Fakes.face([[0, 0, 0], [10, 0, 0], [10, 20, 0]]) # normal +Z
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]))]))
    prim = scene.meshes[0].primitives[0]
    assert_floats_in_delta [0, 0, 0, 0.254, 0, 0, 0.254, 0, -0.508], prim.positions, 1e-9
    assert_floats_in_delta [0, 1, 0] * 3, prim.normals, 1e-9
    assert_equal [0, 1, 2], prim.indices
    assert_nil prim.uvs
  end

  def test_duas_instancias_da_mesma_definicao_pintada_compartilham_malha
    defn = box_definition('Pintada', material: red)
    scene = read(Fakes.model([Fakes.instance(defn), Fakes.instance(defn, transformation: Fakes.translation(50, 0, 0))]))
    assert_equal 1, scene.meshes.size
    assert_equal 2, scene.nodes.size
    assert_equal scene.nodes[0].mesh_index, scene.nodes[1].mesh_index
  end

  def test_cores_herdadas_diferentes_geram_malhas_diferentes
    defn = box_definition('Nua')
    scene = read(Fakes.model([Fakes.instance(defn, material: red), Fakes.instance(defn, material: blue)]))
    assert_equal 2, scene.meshes.size
    names = scene.nodes.map { |n| scene.materials[scene.meshes[n.mesh_index].primitives[0].material_index].name }
    assert_equal %w[Vermelho Azul], names
    assert_equal 2, scene.materials.size
  end

  def test_mesma_cor_herdada_compartilha_malha
    defn = box_definition('Nua')
    scene = read(Fakes.model([Fakes.instance(defn, material: red), Fakes.instance(defn, material: red)]))
    assert_equal 1, scene.meshes.size
  end

  def test_heranca_em_dois_niveis
    inner_face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]])
    grupo = Fakes.group([inner_face])
    externa = Fakes.instance(Fakes.definition('Externa', [grupo]), material: red)
    scene = read(Fakes.model([externa]))

    assert_equal 2, scene.nodes.size
    assert_equal [1], scene.nodes[0].children
    filho = scene.nodes[1]
    prim = scene.meshes[filho.mesh_index].primitives[0]
    assert_equal 'Vermelho', scene.materials[prim.material_index].name
  end

  def test_material_proprio_da_face_vence_o_herdado
    defn = Fakes.definition('Mista', [
      Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: blue),
      Fakes.face([[0, 0, 1], [1, 0, 1], [1, 1, 1]])
    ])
    scene = read(Fakes.model([Fakes.instance(defn, material: red)]))
    names = scene.meshes[0].primitives.map { |p| scene.materials[p.material_index].name }.sort
    assert_equal %w[Azul Vermelho], names
  end

  def test_instancia_mista_pintada_nao_e_compartilhada_entre_cores
    # Definição com uma face sem material: o herdado entra na chave do cache.
    defn = Fakes.definition('Mista', [Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: blue),
                                      Fakes.face([[0, 0, 1], [1, 0, 1], [1, 1, 1]])])
    scene = read(Fakes.model([Fakes.instance(defn, material: red), Fakes.instance(defn, material: blue)]))
    assert_equal 2, scene.meshes.size
  end

  def test_frente_e_verso_diferentes
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red, back_material: blue)
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]))]))
    prim = scene.meshes[0].primitives[0]
    assert_equal({ 'back_material' => 'Azul' }, prim.extras)
    assert_equal 'Vermelho', scene.materials[prim.material_index].name
    # O verso só vira o nome em extras: não entra na lista de materiais.
    assert_equal ['Vermelho'], scene.materials.map(&:name)
  end

  def test_verso_com_textura_nao_grava_textura
    tex = Fakes.texture('v.png', 10.0, 10.0, bytes: Fakes.png_bytes)
    verso = Fakes.material('VersoTex', rgb: [1, 2, 3], texture: tex)
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red, back_material: verso)
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]))]))
    assert_empty tex.writes
    assert_empty scene.textures
    assert_equal({ 'back_material' => 'VersoTex' }, scene.meshes[0].primitives[0].extras)
  end

  def test_verso_herda_o_material_do_componente
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red)
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]), material: blue)]))
    assert_equal({ 'back_material' => 'Azul' }, scene.meshes[0].primitives[0].extras)
  end

  def test_verso_herdado_igual_a_frente_nao_gera_extras
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]])
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]), material: blue)]))
    assert_empty scene.meshes[0].primitives[0].extras
  end

  def test_verso_sem_material_nenhum_nao_gera_extras
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red)
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]))]))
    assert_empty scene.meshes[0].primitives[0].extras
  end

  def test_verso_herdado_entra_na_chave_do_cache
    # Frente pintada, verso sem material: o verso depende do herdado.
    defn = Fakes.definition('F', [Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red)])
    scene = read(Fakes.model([Fakes.instance(defn, material: blue), Fakes.instance(defn, material: blue),
                              Fakes.instance(defn, material: Fakes.material('Verde', rgb: [0, 255, 0]))]))
    assert_equal 2, scene.meshes.size
    assert_equal 'Verde', scene.meshes[scene.nodes[2].mesh_index].primitives[0].extras['back_material']
  end

  def test_definicao_totalmente_pintada_com_instancias_de_cores_diferentes_compartilha_malha
    # Frente e verso pintados: nada herdado é usado, então a malha é única.
    defn = Fakes.definition('Pintada', Fakes.box_faces(1, 1, 1, material: red, back_material: red))
    scene = read(Fakes.model([Fakes.instance(defn, material: blue), Fakes.instance(defn, material: Fakes.material('Verde', rgb: [0, 255, 0]))]))
    assert_equal 1, scene.meshes.size
    assert_equal scene.nodes[0].mesh_index, scene.nodes[1].mesh_index
    assert_equal ['Vermelho'], scene.materials.map(&:name)
  end

  def test_heranca_atravessa_tres_niveis
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]])
    nivel3 = Fakes.group([face])
    nivel2 = Fakes.instance(Fakes.definition('N2', [nivel3]))
    nivel1 = Fakes.group([nivel2], material: blue)
    scene = read(Fakes.model([nivel1]))
    assert_equal 3, scene.nodes.size
    folha = scene.nodes.last
    prim = scene.meshes[folha.mesh_index].primitives[0]
    assert_equal 'Azul', scene.materials[prim.material_index].name
  end

  def test_instancia_filha_com_cor_propria_substitui_a_herdada
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]])
    interno = Fakes.group([face], material: red)
    externo = Fakes.group([interno], material: blue)
    scene = read(Fakes.model([externo]))
    prim = scene.meshes[scene.nodes.last.mesh_index].primitives[0]
    assert_equal 'Vermelho', scene.materials[prim.material_index].name
  end

  def test_poligono_com_indices_negativos
    quad = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]])
    assert quad.mesh(5).polygons.flatten.any?(&:negative?), 'o dublê deveria devolver índices negativos'
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('Q', [quad]))]))
    prim = scene.meshes[0].primitives[0]
    assert_equal 4, prim.positions.size / 3
    assert_equal 6, prim.indices.size
    assert prim.indices.all? { |i| i >= 0 && i < 4 }
  end

  def test_face_em_etiqueta_invisivel_fica_de_fora
    oculta = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], layer: Fakes.layer('Off', visible: false))
    visivel = Fakes.face([[0, 0, 1], [1, 0, 1], [1, 1, 1]])
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('D', [oculta, visivel]))]))
    assert_equal 1, triangles(scene.meshes[0])
    scene = read(Fakes.model([oculta, visivel]))
    assert_equal 1, triangles(scene.meshes[0])
  end

  def test_pasta_de_etiquetas_oculta_esconde_a_entidade
    pasta = Fakes.layer_folder('Pasta', visible: false)
    dentro = Fakes.layer('Na pasta', visible: true, folder: pasta)
    sub = Fakes.layer_folder('Sub', visible: true, folder: pasta)
    funda = Fakes.layer('Na subpasta', visible: true, folder: sub)
    visivel = Fakes.instance(box_definition('Visivel'))
    a = Fakes.instance(box_definition('A'), layer: dentro)
    b = Fakes.instance(box_definition('B'), layer: funda)
    scene = read(Fakes.model([visivel, a, b]))
    assert_equal ['Visivel'], scene.nodes.map(&:name)
  end

  def test_pasta_visivel_nao_esconde
    pasta = Fakes.layer_folder('Pasta', visible: true)
    sub = Fakes.layer_folder('Sub', visible: true, folder: pasta)
    a = Fakes.instance(box_definition('A'), layer: Fakes.layer('L', folder: sub))
    assert_equal ['A'], read(Fakes.model([a])).nodes.map(&:name)
  end

  def test_pasta_oculta_acima_de_pasta_visivel_esconde
    pasta = Fakes.layer_folder('Topo', visible: false)
    sub = Fakes.layer_folder('Sub', visible: true, folder: pasta)
    a = Fakes.instance(box_definition('A'), layer: Fakes.layer('L', folder: sub))
    assert_empty read(Fakes.model([a])).nodes
  end

  def test_etiqueta_de_versao_antiga_sem_folder
    a = Fakes.instance(box_definition('A'), layer: Fakes.legacy_layer('Velha'))
    b = Fakes.instance(box_definition('B'), layer: Fakes.legacy_layer('Velha', visible: false))
    assert_equal ['A'], read(Fakes.model([a, b])).nodes.map(&:name)
  end

  def test_definicao_e_lida_uma_vez_por_definicao
    defn = box_definition('Comum')
    insts = Array.new(5) { |i| Fakes.instance(defn, transformation: Fakes.translation(i, 0, 0)) }
    read(Fakes.model(insts))
    assert_equal 1, defn.entities_calls
  end

  def test_cache_usa_a_identidade_da_definicao_e_nao_o_persistent_id
    a = box_definition('Mesma')
    b = box_definition('Mesma')
    b.instance_variable_set(:@persistent_id, a.persistent_id)
    scene = read(Fakes.model([Fakes.instance(a), Fakes.instance(b)]))
    assert_equal 2, scene.meshes.size
  end

  def test_verso_igual_a_frente_nao_gera_extras
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red, back_material: red)
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]))]))
    assert_empty scene.meshes[0].primitives[0].extras
  end

  def test_pares_diferentes_de_materiais_viram_primitivas_diferentes
    d = Fakes.definition('F', [
      Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: red),
      Fakes.face([[0, 0, 1], [1, 0, 1], [1, 1, 1]], material: blue),
      Fakes.face([[0, 0, 2], [1, 0, 2], [1, 1, 2]], material: red)
    ])
    scene = read(Fakes.model([Fakes.instance(d)]))
    prims = scene.meshes[0].primitives
    assert_equal 2, prims.size
    assert_equal [2, 1], prims.map { |p| p.indices.size / 3 }
  end

  def test_face_oculta_e_etiqueta_invisivel_ficam_de_fora
    visivel = Fakes.instance(box_definition('Visivel'))
    oculta = Fakes.instance(box_definition('Oculta'), hidden: true)
    sem_etiqueta = Fakes.instance(box_definition('Etiq'), layer: Fakes.layer('Escondida', visible: false))
    face_oculta = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], hidden: true)
    defn = Fakes.definition('ComFaceOculta', Fakes.box_faces(1, 1, 1) + [face_oculta])
    com_face_oculta = Fakes.instance(defn)

    scene = read(Fakes.model([visivel, oculta, sem_etiqueta, com_face_oculta]))
    assert_equal %w[Visivel ComFaceOculta], scene.nodes.map(&:name)
    assert_equal 12, triangles(scene.meshes[scene.nodes[1].mesh_index])
  end

  def test_selecao_exporta_so_o_selecionado
    a = Fakes.instance(box_definition('A'))
    b = Fakes.instance(box_definition('B'))
    scene = read(Fakes.model([a, b], selection: [b]))
    assert_equal ['B'], scene.nodes.map(&:name)
    assert_equal 'selection', scene.asset_extras['scope']

    scene = read(Fakes.model([a, b]))
    assert_equal 2, scene.nodes.size
    assert_equal 'model', scene.asset_extras['scope']
  end

  def test_geometria_solta_vira_no_loose_geometry
    faces = Fakes.box_faces(1, 1, 1)
    scene = read(Fakes.model(faces))
    assert_equal 1, scene.nodes.size
    node = scene.nodes[0]
    assert_equal 'loose_geometry', node.extras['kind']
    assert_nil node.matrix
    assert_equal 12, triangles(scene.meshes[node.mesh_index])
    assert_equal [0], scene.root_indices
  end

  def test_geometria_solta_junto_com_instancias
    scene = read(Fakes.model([Fakes.instance(box_definition('A'))] + Fakes.box_faces(1, 1, 1)))
    assert_equal %w[component loose_geometry], scene.nodes.map { |n| n.extras['kind'] }
    assert_equal [0, 1], scene.root_indices
  end

  def test_so_arestas_nao_tem_o_que_exportar
    scene = read(Fakes.model([Fakes.edge, Fakes.edge]))
    assert SceneReader.nothing_to_export?(scene)
    scene = read(Fakes.model([Fakes.edge], selection: [Fakes.edge]))
    assert SceneReader.nothing_to_export?(scene)
    scene = read(Fakes.model([]))
    assert SceneReader.nothing_to_export?(scene)
  end

  def test_com_geometria_ha_o_que_exportar
    scene = read(Fakes.model([Fakes.instance(box_definition)]))
    refute SceneReader.nothing_to_export?(scene)
  end

  # ---- texturas ----

  def textured(name, filename, material_type: nil, bytes: Fakes.png_bytes, **texture_opts)
    tex = Fakes.texture(filename, 20.0, 10.0, bytes: bytes, **texture_opts)
    [Fakes.material(name, rgb: [128, 64, 32], texture: tex, material_type: material_type), tex]
  end

  def one_textured_face(material, uvs: nil)
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: material, uvs: uvs)
    read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]))]))
  end

  def test_textura_jpeg_por_extensao_sem_diferenciar_maiusculas
    mat, tex = textured('Madeira', 'madeira.JPG', bytes: Fakes.jpeg_bytes)
    scene = one_textured_face(mat)
    assert_equal 'image/jpeg', scene.textures[0].mime_type
    assert tex.writes[0][0].end_with?('.jpg')
    assert tex.writes[0][0].start_with?(@tmp)
    assert_equal false, tex.writes[0][1]
    assert_equal Fakes.jpeg_bytes, scene.textures[0].bytes
    m = scene.materials[0]
    assert_equal 0, m.texture_index
    assert_equal({ 'name' => 'Madeira', 'display_name' => 'Madeira',
                   'texture_size_mm' => [508.0, 254.0], 'colorized' => false }, m.extras)
  end

  def test_textura_bmp_e_gravada_como_png
    mat, tex = textured('Azulejo', 'x.bmp')
    scene = one_textured_face(mat)
    assert tex.writes[0][0].end_with?('.png')
    assert_equal 'image/png', scene.textures[0].mime_type
  end

  def test_tipo_da_imagem_vem_dos_bytes_e_nao_da_extensao
    # Pedimos .jpg mas o SketchUp gravou PNG: vale o que está no arquivo.
    mat, = textured('Enganada', 'x.jpg', bytes: Fakes.png_bytes)
    scene = one_textured_face(mat)
    assert_equal 'image/png', scene.textures[0].mime_type

    mat, = textured('Enganada2', 'x.png', bytes: Fakes.jpeg_bytes)
    scene = one_textured_face(mat)
    assert_equal 'image/jpeg', scene.textures[0].mime_type
  end

  def test_formato_desconhecido_vira_so_cor_com_aviso
    mat, = textured('Bmp', 'x.bmp', bytes: Fakes.bmp_bytes)
    scene = one_textured_face(mat)
    assert_empty scene.textures
    assert_nil scene.materials[0].texture_index
    refute scene.materials[0].extras.key?('colorized')
    assert_equal 1, scene.warnings.size
    assert_includes scene.warnings[0], 'Bmp'
  end

  def test_arquivo_vazio_vira_so_cor_com_aviso
    mat, = textured('Vazio', 'x.png', bytes: ''.b)
    scene = one_textured_face(mat)
    assert_empty scene.textures
    assert_equal 1, scene.warnings.size
  end

  def test_textura_colorizada
    mat, tex = textured('Tingida', 'x.png', material_type: 2)
    scene = one_textured_face(mat)
    assert_equal true, tex.writes[0][1]
    assert_equal true, scene.materials[0].extras['colorized']
  end

  def test_falha_ao_gravar_textura_vira_cor_com_aviso
    [{ write_result: false }, { raise_on_write: true }].each do |opts|
      mat, = textured('Quebrada', 'q.png', **opts)
      scene = one_textured_face(mat)
      assert_empty scene.textures
      m = scene.materials[0]
      assert_nil m.texture_index
      refute m.extras.key?('texture_size_mm')
      refute m.extras.key?('colorized')
      assert_equal 1, scene.warnings.size
      assert_includes scene.warnings[0], 'Quebrada'
      assert_nil scene.meshes[0].primitives[0].uvs
    end
  end

  def test_material_so_com_cor
    mat = Fakes.material('Cor', rgb: [255, 128, 0], alpha: 0.5)
    scene = one_textured_face(mat)
    m = scene.materials[0]
    assert_in_delta 1.0, m.base_color[0]
    assert_in_delta 0.2158, m.base_color[1], 1e-3
    assert_in_delta 0.0, m.base_color[2]
    assert_in_delta 0.5, m.base_color[3]
    assert_equal({ 'name' => 'Cor', 'display_name' => 'Cor' }, m.extras)
    assert_nil scene.meshes[0].primitives[0].uvs
  end

  def test_uv_de_face_pintada_nao_e_dividida
    mat, = textured('Madeira', 'm.png')
    scene = one_textured_face(mat, uvs: [[0.5, 0.25], [1.0, 0.0], [1.0, 1.0]])
    assert_floats_in_delta [0.5, 0.75, 1.0, 1.0, 1.0, 0.0], scene.meshes[0].primitives[0].uvs, 1e-9
  end

  def test_uv_com_q_e_dividida_por_q
    mat, = textured('Madeira', 'm.png')
    scene = one_textured_face(mat, uvs: [[1.0, 0.5, 2.0], [0, 0, 1.0], [0, 0, 1.0]])
    assert_floats_in_delta [0.5, 0.75], scene.meshes[0].primitives[0].uvs[0, 2], 1e-9
  end

  def test_uv_herdada_e_dividida_pelo_tamanho_da_textura
    mat, = textured('Madeira', 'm.png') # 20 x 10 polegadas
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], uvs: [[10.0, 5.0], [20.0, 0.0], [20.0, 10.0]])
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]), material: mat)]))
    assert_floats_in_delta [0.5, 0.5, 1.0, 1.0, 1.0, 0.0], scene.meshes[0].primitives[0].uvs, 1e-9
  end

  # ---- matrizes, atributos, unidades ----

  def test_instancia_espelhada_tem_determinante_negativo
    inst = Fakes.instance(box_definition, transformation: Fakes.scaling(-1, 1, 1))
    m = read(Fakes.model([inst])).nodes[0].matrix
    assert_operator MatrixHelper.determinant3(m), :<, 0
    assert_floats_in_delta [-1, 0, 0], m[0, 3], 1e-9
  end

  def test_escala_nao_uniforme_preservada
    inst = Fakes.instance(box_definition, transformation: Fakes.scaling(2, 3, 4))
    m = read(Fakes.model([inst])).nodes[0].matrix
    assert_floats_in_delta [2, 4, 3], [m[0], m[5], m[10]], 1e-9
  end

  def test_dynamic_attributes_filtrados_e_mesclados
    defn = Fakes.definition('Din', Fakes.box_faces(1, 1, 1), attributes: {
      'dynamic_attributes' => { 'largura' => 10, 'cor' => 'azul', '_oculto' => 1,
                                '_name' => 'Din', 'lista' => [1, 2], 'ativo' => true, 'nada' => nil }
    })
    inst = Fakes.instance(defn, attributes: {
      'dynamic_attributes' => { 'largura' => 20.5, 'extra' => false, '_x' => 'y', 'h' => { 'a' => 1 } }
    })
    scene = read(Fakes.model([inst]))
    assert_equal({ 'largura' => 20.5, 'cor' => 'azul', '_name' => 'Din', 'ativo' => true, 'extra' => false },
                 scene.nodes[0].extras['dynamic_attributes'])
  end

  def test_dynamic_attributes_aceita_length_como_float_em_polegadas
    inst = Fakes.instance(box_definition, attributes: {
      'dynamic_attributes' => { 'altura' => ::Length.new(30.5), 'outro' => Object.new }
    })
    attrs = read(Fakes.model([inst])).nodes[0].extras['dynamic_attributes']
    assert_equal({ 'altura' => 30.5 }, attrs)
    assert_instance_of Float, attrs['altura']
  end

  def test_dynamic_attributes_so_com_chaves_filtradas_e_omitido
    inst = Fakes.instance(box_definition, attributes: { 'dynamic_attributes' => { '_a' => 1 } })
    refute read(Fakes.model([inst])).nodes[0].extras.key?('dynamic_attributes')
  end

  def test_unidades_do_modelo
    { 0 => 'in', 1 => 'ft', 2 => 'mm', 3 => 'cm', 4 => 'm', 5 => 'yd' }.each do |code, name|
      scene = read(Fakes.model([], units: code))
      assert_equal name, scene.asset_extras['model_units']
    end
  end

  def test_unidade_desconhecida_vira_polegada
    assert_equal 'in', read(Fakes.model([], units: 99)).asset_extras['model_units']
  end

  def test_extras_do_asset
    scene = read(Fakes.model([], title: 'Cozinha'))
    ex = scene.asset_extras
    assert_equal 'Cozinha', ex['model_name']
    assert_equal EXPORTER_VERSION, ex['exporter_version']
    assert_equal Sketchup.version, ex['sketchup_version']
  end

  def test_profundidade_maxima_para_com_aviso
    defn = Fakes.definition('Folha', Fakes.box_faces(1, 1, 1))
    atual = Fakes.instance(defn)
    70.times { atual = Fakes.instance(Fakes.definition('Nivel', [atual])) }
    scene = read(Fakes.model([atual]))
    assert_equal SceneReader::MAX_DEPTH, scene.nodes.size
    assert_equal 1, scene.warnings.size
  end

  # ---- matriz cisalhada (não decomponível em TRS) ----

  def shear_transform
    Fakes.translation(5, 6, 7) * Fakes.scaling(2, 1, 1) * Fakes.rotation_z(45)
  end

  def corners(faces)
    faces.flat_map { |f| f.points.map(&:to_a) }
  end

  def world(transform, points)
    points.flat_map { |p| Coords.point(*MatrixHelper.apply(transform.to_a, p)) }
  end

  # Cada triângulo deve ter o sentido coerente com a normal gravada.
  def assert_triangles_agree_with_normals(prim)
    pos = prim.positions.each_slice(3).to_a
    nor = prim.normals.each_slice(3).to_a
    prim.indices.each_slice(3) do |a, b, c|
      e1 = pos[b].zip(pos[a]).map { |x, y| x - y }
      e2 = pos[c].zip(pos[a]).map { |x, y| x - y }
      cross = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
      dot = cross.zip(nor[a]).inject(0.0) { |sum, (x, y)| sum + x * y }
      assert_operator dot, :>, 0, 'triângulo com sentido contrário à normal'
      assert_in_delta 1.0, Math.sqrt(nor[a].inject(0.0) { |sum, x| sum + x * x }), 1e-9
      assert_in_delta 0.0, e1.zip(nor[a]).inject(0.0) { |sum, (x, y)| sum + x * y }, 1e-9
    end
  end

  def test_matriz_cisalhada_e_embutida_nos_vertices
    faces = Fakes.box_faces(1, 2, 3)
    inst = Fakes.instance(Fakes.definition('Caixa', faces), transformation: shear_transform)
    scene = read(Fakes.model([inst]))

    node = scene.nodes[0]
    assert_nil node.matrix
    prim = scene.meshes[node.mesh_index].primitives[0]
    assert_floats_in_delta world(shear_transform, corners(faces)), prim.positions, 1e-9
    assert_triangles_agree_with_normals(prim)
  end

  def test_matriz_cisalhada_nao_entra_no_cache_compartilhado
    defn = box_definition('Caixa')
    scene = read(Fakes.model([Fakes.instance(defn), Fakes.instance(defn, transformation: shear_transform),
                              Fakes.instance(defn, transformation: shear_transform),
                              Fakes.instance(defn, transformation: Fakes.translation(1, 0, 0))]))
    assert_equal 3, scene.meshes.size
    assert_equal scene.nodes[0].mesh_index, scene.nodes[3].mesh_index
    refute_equal scene.nodes[1].mesh_index, scene.nodes[2].mesh_index
    refute_nil scene.nodes[0].matrix
    assert_nil scene.nodes[1].matrix
    assert_equal 12, triangles(scene.meshes[scene.nodes[0].mesh_index])
  end

  def test_cisalhamento_propaga_para_toda_a_subarvore
    filha_faces = Fakes.box_faces(1, 1, 1)
    filha = Fakes.instance(Fakes.definition('Filha', filha_faces), transformation: Fakes.translation(10, 0, 0) * Fakes.rotation_z(20))
    neta_faces = Fakes.box_faces(2, 2, 2)
    neta = Fakes.group(neta_faces, transformation: Fakes.translation(0, 4, 0))
    pai_faces = Fakes.box_faces(3, 3, 3)
    pai = Fakes.instance(Fakes.definition('Pai', pai_faces + [filha, neta]), transformation: shear_transform)
    scene = read(Fakes.model([pai]))

    assert_equal 3, scene.nodes.size
    scene.nodes.each { |n| assert_nil n.matrix }
    t_pai = shear_transform
    t_filha = t_pai * Fakes.translation(10, 0, 0) * Fakes.rotation_z(20)
    t_neta = t_pai * Fakes.translation(0, 4, 0)
    {
      0 => [t_pai, pai_faces], 1 => [t_filha, filha_faces], 2 => [t_neta, neta_faces]
    }.each do |i, (t, faces)|
      prim = scene.meshes[scene.nodes[i].mesh_index].primitives[0]
      assert_floats_in_delta world(t, corners(faces)), prim.positions, 1e-9, "nó #{i}"
      assert_triangles_agree_with_normals(prim)
    end
  end

  def test_cisalhamento_so_afeta_a_subarvore_dele
    cis = Fakes.instance(box_definition('Cis'), transformation: shear_transform)
    normal = Fakes.instance(box_definition('Normal'), transformation: Fakes.translation(1, 0, 0))
    pai = Fakes.group([normal], transformation: Fakes.translation(2, 0, 0))
    scene = read(Fakes.model([pai, cis]))
    assert_equal 3, scene.nodes.size
    refute_nil scene.nodes[0].matrix
    refute_nil scene.nodes[1].matrix
    assert_nil scene.nodes[2].matrix
  end

  def test_cisalhamento_com_espelho_mantem_o_sentido_dos_triangulos
    t = Fakes.scaling(-2, 1, 1) * Fakes.rotation_z(45)
    assert_operator MatrixHelper.determinant3(t.to_a), :<, 0
    faces = Fakes.box_faces(1, 2, 3)
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('C', faces), transformation: t)]))
    assert_nil scene.nodes[0].matrix
    prim = scene.meshes[0].primitives[0]
    assert_floats_in_delta world(t, corners(faces)), prim.positions, 1e-9
    assert_triangles_agree_with_normals(prim)
  end

  def test_cisalhamento_com_textura_mantem_as_uvs
    tex = Fakes.texture('m.png', 20.0, 10.0, bytes: Fakes.png_bytes)
    mat = Fakes.material('Mad', rgb: [1, 2, 3], texture: tex)
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: mat, uvs: [[0, 0], [1, 0], [1, 1]])
    scene = read(Fakes.model([Fakes.instance(Fakes.definition('F', [face]), transformation: shear_transform)]))
    assert_floats_in_delta [0, 1, 1, 1, 1, 0], scene.meshes[0].primitives[0].uvs
  end

  def test_matriz_com_w_diferente_de_um_nao_e_confundida_com_cisalhamento
    m = MatrixHelper.rotation_z(30).map { |v| v * 0.5 }
    m[15] = 0.5
    inst = Fakes.instance(box_definition, transformation: Geom::Transformation.new(m))
    refute_nil read(Fakes.model([inst])).nodes[0].matrix
  end
end
