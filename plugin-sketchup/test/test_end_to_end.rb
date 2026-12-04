# frozen_string_literal: true

require_relative 'test_helper'
require 'tmpdir'
require 'fileutils'
require 'minitest/mock'
require 'sketchup.rb'
require 'sample_cabinet'
require 'furniture_cad_exporter/exporter'

class TestEndToEnd < Minitest::Test
  include FurnitureCad::SketchupExporter
  include GlbHelper

  Exporter = FurnitureCad::SketchupExporter

  def setup
    @dir = Dir.mktmpdir('e2e_test')
    @path = File.join(@dir, 'saida.glb')
  end

  def teardown
    FileUtils.remove_entry(@dir)
  end

  def test_exporta_o_armario_de_exemplo
    summary = Exporter.export(Fakes.sample_cabinet_model, @path)

    assert_equal({ nodes: 14, meshes: 6, triangles: 72, materials: 2, textures: 1, warnings: [] }, summary)
    json, bin = parse_glb(File.binread(@path))
    assert_equal 1, json['asset']['extras']['furniture_cad']['schema_version']
    assert_equal 'model', json['asset']['extras']['furniture_cad']['scope']
    assert_equal 14, json['nodes'].size
    assert_equal 3, json['scenes'][0]['nodes'].size
    assert_equal 'image/png', json['images'][0]['mimeType']
    assert_equal Fakes.png_bytes(8, 8).bytesize, json['bufferViews'][json['images'][0]['bufferView']]['byteLength']
    assert_equal bin.bytesize, json['buffers'][0]['byteLength']
    nomes = json['nodes'].map { |n| n['name'] }
    assert_includes nomes, 'Armário espelhado'
    espelhado = json['nodes'].find { |n| n['name'] == 'Armário espelhado' }
    assert_operator MatrixHelper.determinant3(espelhado['matrix']), :<, 0
  end

  def test_armario_de_exemplo_tem_no_cisalhado_sem_matriz
    Exporter.export(Fakes.sample_cabinet_model, @path)
    json, = parse_glb(File.binread(@path))
    cis = json['nodes'].find { |n| n['name'] == 'Conjunto cisalhado' }
    refute_nil cis
    refute cis.key?('matrix')
    filho = json['nodes'][cis['children'][0]]
    refute filho.key?('matrix')
  end

  def test_usa_sketchup_temp_dir_quando_existe
    base = File.join(@dir, 'sketchup_tmp')
    Dir.mkdir(base)
    Sketchup.define_singleton_method(:temp_dir) { base }
    begin
      tex = Fakes.texture('t.png', 10.0, 10.0, bytes: Fakes.png_bytes)
      mat = Fakes.material('T', rgb: [1, 2, 3], texture: tex)
      face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: mat)
      Exporter.export(Fakes.model([face]), @path)
      assert tex.writes[0][0].start_with?(base + File::SEPARATOR)
      assert_empty Dir.children(base)
    ensure
      Sketchup.singleton_class.send(:remove_method, :temp_dir)
    end
  end

  def test_falha_na_limpeza_nao_vira_erro_nem_esconde_o_resultado
    falha = ->(*_args) { raise Errno::EACCES, 'sem permissão' }
    FileUtils.stub(:remove_entry, falha) do
      summary = Exporter.export(Fakes.sample_cabinet_model, @path)
      assert_equal 14, summary[:nodes]
    end
    assert File.exist?(@path)
  end

  def test_falha_na_limpeza_nao_esconde_a_excecao_original
    falha = ->(*_args) { raise Errno::EACCES, 'sem permissão' }
    FileUtils.stub(:remove_entry, falha) do
      assert_raises(Exporter::NothingToExport) { Exporter.export(Fakes.model([]), @path) }
    end
  end

  def test_modelo_vazio_levanta_e_nao_cria_arquivo
    assert_raises(NothingToExport) { Exporter.export(Fakes.model([]), @path) }
    refute File.exist?(@path)
    refute File.exist?(@path + '.tmp')
  end

  def test_so_arestas_levanta_nothing_to_export
    assert_raises(NothingToExport) { Exporter.export(Fakes.model([Fakes.edge]), @path) }
    refute File.exist?(@path)
  end

  def test_nothing_to_export_nao_apaga_arquivo_existente
    File.binwrite(@path, 'antigo')
    assert_raises(NothingToExport) { Exporter.export(Fakes.model([]), @path) }
    assert_equal 'antigo', File.binread(@path)
  end

  def test_diretorio_temporario_de_texturas_e_removido
    tex = Fakes.texture('t.png', 10.0, 10.0, bytes: Fakes.png_bytes)
    mat = Fakes.material('T', rgb: [1, 2, 3], texture: tex)
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: mat)
    Exporter.export(Fakes.model([face]), @path)
    tmp = File.dirname(tex.writes[0][0])
    refute_equal @dir, tmp
    refute File.exist?(tmp), 'diretório temporário deveria ter sido removido'
  end

  def test_diretorio_temporario_removido_mesmo_com_falha
    tex = Fakes.texture('t.png', 10.0, 10.0, bytes: Fakes.png_bytes)
    mat = Fakes.material('T', rgb: [1, 2, 3], texture: tex)
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: mat)
    # Destino em diretório inexistente: a gravação falha depois da leitura.
    assert_raises(SystemCallError) do
      Exporter.export(Fakes.model([face]), File.join(@dir, 'nao_existe', 'x.glb'))
    end
    refute File.exist?(File.dirname(tex.writes[0][0]))
  end

  def test_aviso_de_textura_vai_no_resumo
    tex = Fakes.texture('t.png', 10.0, 10.0, bytes: Fakes.png_bytes, write_result: false)
    mat = Fakes.material('Falha', rgb: [1, 2, 3], texture: tex)
    face = Fakes.face([[0, 0, 0], [1, 0, 0], [1, 1, 0]], material: mat)
    summary = Exporter.export(Fakes.model([face]), @path)
    assert_equal 1, summary[:warnings].size
    assert_equal 0, summary[:textures]
    assert File.exist?(@path)
  end

  def test_selecao_vira_escopo_selection
    modelo = Fakes.sample_cabinet_model
    primeiro = modelo.entities.first
    modelo = Fakes.model(modelo.entities, selection: [primeiro])
    summary = Exporter.export(modelo, @path)
    assert_equal 6, summary[:nodes]
    json, = parse_glb(File.binread(@path))
    assert_equal 'selection', json['asset']['extras']['furniture_cad']['scope']
  end
end
