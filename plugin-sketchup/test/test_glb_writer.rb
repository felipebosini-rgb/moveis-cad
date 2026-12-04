# frozen_string_literal: true

require_relative 'test_helper'
require 'minitest/mock'
require 'tmpdir'
require 'fileutils'
require 'furniture_cad_exporter/scene'
require 'furniture_cad_exporter/glb_writer'

class TestGlbWriter < Minitest::Test
  include FurnitureCad::SketchupExporter
  include GlbHelper

  # PNG 1x1 vermelho, bytes fixos.
  PNG_1X1 = [
    '89504e470d0a1a0a0000000d49484452000000010000000108020000009077' \
    '53de0000000c4944415408d763f8cfc000000301010018dd8db00000000049454e44ae426082'
  ].pack('H*').freeze

  def triangle_primitive(**extra)
    Primitive.new(
      positions: [0, 0, 0, 1, 0, 0, 0, 2, 0].map(&:to_f),
      normals: [0, 0, 1, 0, 0, 1, 0, 0, 1].map(&:to_f),
      indices: [0, 1, 2],
      **extra
    )
  end

  def triangle_scene(materials: [], textures: [], node_extras: {}, matrix: nil, name: 'tri', primitive_extras: {})
    scene = Scene.new
    scene.meshes << Mesh.new(name: 'm', primitives: [triangle_primitive(material_index: materials.empty? ? nil : 0, extras: primitive_extras)])
    scene.nodes << Node.new(name: name, mesh_index: 0, matrix: matrix, extras: node_extras)
    scene.root_indices << 0
    scene.materials.concat(materials)
    scene.textures.concat(textures)
    scene
  end

  def test_cabecalho_e_chunks
    bytes = GlbWriter.new(triangle_scene).to_bytes
    assert_equal Encoding::ASCII_8BIT, bytes.encoding
    json, bin = parse_glb(bytes)
    assert_equal '2.0', json['asset']['version']
    assert_match(/FurnitureCad SketchUp Exporter /, json['asset']['generator'])
    refute_nil bin
  end

  def test_triangulo_accessors_e_buffer_views
    json, bin = parse_glb(GlbWriter.new(triangle_scene).to_bytes)
    prim = json['meshes'][0]['primitives'][0]
    pos = json['accessors'][prim['attributes']['POSITION']]
    assert_equal 3, pos['count']
    assert_equal 5126, pos['componentType']
    assert_equal 'VEC3', pos['type']
    assert_equal [0.0, 0.0, 0.0], pos['min']
    assert_equal [1.0, 2.0, 0.0], pos['max']
    idx = json['accessors'][prim['indices']]
    assert_equal 5125, idx['componentType']
    assert_equal 3, idx['count']
    assert_equal 'SCALAR', idx['type']
    assert_equal 4, prim['mode'] if prim.key?('mode')
    json['bufferViews'].each { |bv| assert_equal 0, bv['byteOffset'] % 4 }
    assert_equal json['bufferViews'][pos['bufferView']]['target'], 34962
    assert_equal json['bufferViews'][idx['bufferView']]['target'], 34963
    assert_equal bin.bytesize, json['buffers'][0]['byteLength']

    pbv = json['bufferViews'][pos['bufferView']]
    floats = bin.byteslice(pbv['byteOffset'], pbv['byteLength']).unpack('e*')
    assert_equal [0, 0, 0, 1, 0, 0, 0, 2, 0], floats
    ibv = json['bufferViews'][idx['bufferView']]
    assert_equal [0, 1, 2], bin.byteslice(ibv['byteOffset'], ibv['byteLength']).unpack('V*')
  end

  def test_cena_vazia
    json, bin = parse_glb(GlbWriter.new(Scene.new).to_bytes)
    assert_nil bin
    %w[nodes meshes materials textures images samplers buffers bufferViews accessors].each do |key|
      refute json.key?(key), "não deveria ter #{key}"
    end
    assert_equal 0, json['scene']
    refute json['scenes'][0].key?('nodes')
  end

  def test_uvs_e_normais_viram_atributos
    scene = triangle_scene
    scene.meshes[0].primitives[0].uvs = [0, 0, 1, 0, 0, 1].map(&:to_f)
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    attrs = json['meshes'][0]['primitives'][0]['attributes']
    assert_equal %w[NORMAL POSITION TEXCOORD_0], attrs.keys.sort
    assert_equal 'VEC2', json['accessors'][attrs['TEXCOORD_0']]['type']
  end

  def test_material_com_textura_png
    scene = triangle_scene(
      materials: [Material.new(name: 'Madeira', base_color: [0.5, 0.5, 0.5, 1.0], texture_index: 0)],
      textures: [Texture.new(name: 'Madeira', mime_type: 'image/png', bytes: PNG_1X1)]
    )
    json, bin = parse_glb(GlbWriter.new(scene).to_bytes)
    img = json['images'][0]
    assert_equal 'image/png', img['mimeType']
    bv = json['bufferViews'][img['bufferView']]
    assert_equal 0, bv['byteOffset'] % 4
    refute bv.key?('target')
    assert_equal PNG_1X1, bin.byteslice(bv['byteOffset'], bv['byteLength'])
    assert_equal 0, json['textures'][0]['source']
    assert_equal 0, json['textures'][0]['sampler']
    pbr = json['materials'][0]['pbrMetallicRoughness']
    assert_equal [1, 1, 1, 1], pbr['baseColorFactor']
    assert_equal 0, pbr['baseColorTexture']['index']
    sampler = json['samplers'][0]
    assert_equal 10_497, sampler['wrapS']
    assert_equal 10_497, sampler['wrapT']
    assert_equal 9987, sampler['minFilter']
    assert_equal 9729, sampler['magFilter']
  end

  def test_material_padrao_e_alfa
    mats = [Material.new(name: 'Vidro', base_color: [0.1, 0.2, 0.3, 0.5])]
    json, = parse_glb(GlbWriter.new(triangle_scene(materials: mats)).to_bytes)
    m = json['materials'][0]
    assert_equal 'BLEND', m['alphaMode']
    assert_equal true, m['doubleSided']
    assert_equal 0.0, m['pbrMetallicRoughness']['metallicFactor']
    assert_equal 0.8, m['pbrMetallicRoughness']['roughnessFactor']
    assert_equal [0.1, 0.2, 0.3, 0.5], m['pbrMetallicRoughness']['baseColorFactor']
    refute json.key?('textures')
    refute json.key?('samplers')
  end

  def test_material_opaco_sem_alpha_mode
    mats = [Material.new(name: 'Opaco', base_color: [1, 0, 0, 1.0])]
    json, = parse_glb(GlbWriter.new(triangle_scene(materials: mats)).to_bytes)
    refute json['materials'][0].key?('alphaMode')
  end

  def test_nomes_com_acentos_aspas_e_emoji
    nome = "Armário “João” 🪚"
    mats = [Material.new(name: nome)]
    scene = triangle_scene(materials: mats, name: nome)
    bytes = GlbWriter.new(scene).to_bytes
    json, = parse_glb(bytes)
    assert_equal nome, json['nodes'][0]['name']
    assert_equal nome, json['materials'][0]['name']
    json_len = bytes.byteslice(12, 4).unpack1('V')
    assert_equal 0, json_len % 4
    # O comprimento é em bytes: com emoji e acentos difere do número de caracteres.
    json_text = bytes.byteslice(20, json_len).force_encoding('UTF-8')
    assert json_text.valid_encoding?
    assert_operator json_text.bytesize, :>, json_text.length
  end

  def test_extras_do_asset_e_dos_nos
    scene = triangle_scene(node_extras: { 'kind' => 'component', 'persistent_id' => 7 })
    scene.asset_extras = { 'scope' => 'model' }
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    asset = json['asset']['extras']['furniture_cad']
    assert_equal 1, asset['schema_version']
    assert_equal 'model', asset['scope']
    assert_equal({ 'kind' => 'component', 'persistent_id' => 7 }, json['nodes'][0]['extras']['furniture_cad'])
  end

  def test_extras_vazios_sao_omitidos
    json, = parse_glb(GlbWriter.new(triangle_scene).to_bytes)
    refute json['nodes'][0].key?('extras')
    refute json['meshes'][0]['primitives'][0].key?('extras')
    assert_equal 1, json['asset']['extras']['furniture_cad']['schema_version']
  end

  def test_extras_de_primitiva_e_material
    mats = [Material.new(name: 'A', extras: { 'name' => 'A', 'display_name' => 'A!' })]
    scene = triangle_scene(materials: mats, primitive_extras: { 'back_material' => 'B' })
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    assert_equal({ 'back_material' => 'B' }, json['meshes'][0]['primitives'][0]['extras']['furniture_cad'])
    assert_equal 'A!', json['materials'][0]['extras']['furniture_cad']['display_name']
  end

  def test_matriz_identidade_omitida_e_translacao_gravada
    json, = parse_glb(GlbWriter.new(triangle_scene(matrix: MatrixHelper::IDENTITY.dup)).to_bytes)
    refute json['nodes'][0].key?('matrix')

    m = MatrixHelper.translation(0.1, 0.2, 0.3)
    json, = parse_glb(GlbWriter.new(triangle_scene(matrix: m)).to_bytes)
    assert_equal m, json['nodes'][0]['matrix']
  end

  def test_primitivas_sem_triangulos_e_malhas_vazias_sao_descartadas
    scene = Scene.new
    scene.meshes << Mesh.new(name: 'vazia', primitives: [Primitive.new(positions: [], indices: [])])
    scene.meshes << Mesh.new(name: 'ok', primitives: [
      Primitive.new(positions: [], indices: []), triangle_primitive
    ])
    scene.nodes << Node.new(name: 'a', mesh_index: 0)
    scene.nodes << Node.new(name: 'b', mesh_index: 1)
    scene.root_indices.concat([0, 1])
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    assert_equal 1, json['meshes'].size
    assert_equal 1, json['meshes'][0]['primitives'].size
    refute json['nodes'][0].key?('mesh')
    assert_equal 0, json['nodes'][1]['mesh']
  end

  def test_hierarquia_filhos_e_raizes
    scene = triangle_scene
    scene.nodes << Node.new(name: 'filho')
    scene.nodes[0].children << 1
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    assert_equal [1], json['nodes'][0]['children']
    refute json['nodes'][1].key?('children')
    assert_equal [0], json['scenes'][0]['nodes']
  end

  def test_write_grava_e_nao_deixa_temporario
    Dir.mktmpdir do |dir|
      path = File.join(dir, 'a.glb')
      GlbWriter.new(triangle_scene).write(path)
      assert File.exist?(path)
      refute File.exist?(path + '.tmp')
      assert_equal 'glTF', File.binread(path, 4)
    end
  end

  def test_write_com_falha_preserva_arquivo_existente
    Dir.mktmpdir do |dir|
      path = File.join(dir, 'a.glb')
      File.binwrite(path, 'antigo')
      writer = GlbWriter.new(triangle_scene)
      def writer.to_bytes
        raise 'falhou'
      end
      assert_raises(RuntimeError) { writer.write(path) }
      assert_equal 'antigo', File.binread(path)
      refute File.exist?(path + '.tmp')
    end
  end

  def test_write_com_falha_de_gravacao_nao_deixa_temporario
    Dir.mktmpdir do |dir|
      path = File.join(dir, 'a.glb')
      File.binwrite(path, 'antigo')
      writer = GlbWriter.new(triangle_scene)
      # Força a falha na etapa de renomear: destino é um diretório.
      FileUtils.rm(path)
      Dir.mkdir(path)
      assert_raises(SystemCallError) { writer.write(path) }
      refute File.exist?(path + '.tmp')
    end
  end

  def test_nunca_usa_o_temporario_com_nome_previsivel
    Dir.mktmpdir do |dir|
      path = File.join(dir, 'a.glb')
      File.binwrite(path + '.tmp', 'arquivo do usuario')
      GlbWriter.new(triangle_scene).write(path)
      assert_equal 'arquivo do usuario', File.binread(path + '.tmp')
      assert_equal %w[a.glb a.glb.tmp], Dir.children(dir).sort
    end
  end

  def test_falha_no_meio_da_gravacao_preserva_destino_e_nao_deixa_temporario
    Dir.mktmpdir do |dir|
      path = File.join(dir, 'a.glb')
      File.binwrite(path, 'antigo')
      parcial = lambda do |destino, dados|
        File.open(destino, 'wb') { |f| f.write(dados.byteslice(0, 10)) }
        raise Errno::ENOSPC
      end
      File.stub(:binwrite, parcial) do
        assert_raises(Errno::ENOSPC) { GlbWriter.new(triangle_scene).write(path) }
      end
      assert_equal 'antigo', File.binread(path)
      assert_equal ['a.glb'], Dir.children(dir)
    end
  end

  def test_min_max_sao_calculados_em_float32
    scene = triangle_scene
    scene.meshes[0].primitives[0].positions = [0.1, 0.3, 0.7, 1.1, 0.3, 0.7, 0.1, 2.3, 0.7]
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    pos = json['accessors'][json['meshes'][0]['primitives'][0]['attributes']['POSITION']]
    f32 = ->(v) { [v].pack('e').unpack1('e') }
    assert_equal [f32.call(0.1), f32.call(0.3), f32.call(0.7)], pos['min']
    assert_equal [f32.call(1.1), f32.call(2.3), f32.call(0.7)], pos['max']
    refute_equal 0.1, pos['min'][0]
  end

  def test_tolerancia_da_identidade
    quase = MatrixHelper::IDENTITY.dup
    quase[12] = 1e-10
    json, = parse_glb(GlbWriter.new(triangle_scene(matrix: quase)).to_bytes)
    refute json['nodes'][0].key?('matrix')

    longe = MatrixHelper::IDENTITY.dup
    longe[12] = 1e-8
    json, = parse_glb(GlbWriter.new(triangle_scene(matrix: longe)).to_bytes)
    assert json['nodes'][0].key?('matrix')
  end

  def test_texto_com_utf8_invalido_e_saneado
    ruim = "Madeira \xFF\xFEcarvalho".dup.force_encoding('UTF-8')
    refute ruim.valid_encoding?
    binario = "Bin\xE9rio".dup.force_encoding('ASCII-8BIT')
    scene = triangle_scene(name: ruim, node_extras: { 'definition_name' => ruim, ruim => binario })
    json, = parse_glb(GlbWriter.new(scene).to_bytes)
    assert_equal "Madeira \uFFFD\uFFFDcarvalho", json['nodes'][0]['name']
    extras = json['nodes'][0]['extras']['furniture_cad']
    assert_equal "Madeira \uFFFD\uFFFDcarvalho", extras['definition_name']
    assert_equal "Bin\uFFFDrio", extras["Madeira \uFFFD\uFFFDcarvalho"]
  end
end
