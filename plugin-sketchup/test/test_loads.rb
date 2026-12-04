# frozen_string_literal: true

require_relative 'test_helper'
require 'tmpdir'
require 'fileutils'
require 'sketchup.rb'
require 'extensions.rb'
require 'ui'
require 'sample_cabinet'

# Carrega o carregador e o main.rb sob dublês de UI e SketchupExtension, para
# pegar erro de sintaxe, de nome e de ligação do comando.
class TestLoads < Minitest::Test
  include FurnitureCad::SketchupExporter

  ROOT = File.expand_path('..', __dir__)

  def setup
    @dir = Dir.mktmpdir('loads_test')
    UI.reset!
    $file_loaded_registry.clear
    Sketchup.status_text = nil
  end

  def teardown
    FileUtils.remove_entry(@dir)
  end

  def load_all
    # `load` (não `require`) para reavaliar os arquivos a cada teste; o aviso de
    # "method redefined" que isso causa é esperado.
    verbose = $VERBOSE
    $VERBOSE = nil
    load File.join(ROOT, 'furniture_cad_exporter.rb')
    ext = Sketchup.registered_extensions.last[0]
    load File.join(ROOT, "#{ext.path}.rb")
    $VERBOSE = verbose
    ext
  end

  def command
    load_all
    UI.menu('Extensions').items.last
  end

  def test_carregador_registra_a_extensao
    ext = load_all
    assert_equal 'Axiordos Arq – Exportador', ext.name
    assert_equal 'furniture_cad_exporter/main', ext.path
    assert_equal EXPORTER_VERSION, ext.version
    refute_empty ext.description
    refute_empty ext.creator
    assert_equal true, Sketchup.registered_extensions.last[1]
  end

  def test_carregar_duas_vezes_nao_duplica
    load_all
    antes = Sketchup.registered_extensions.size
    load File.join(ROOT, 'furniture_cad_exporter.rb')
    assert_equal antes, Sketchup.registered_extensions.size
  end

  def test_main_cria_menu_e_barra
    cmd = command
    assert_equal 'Exportar para o Axiordos Arq', cmd.text
    assert cmd.small_icon.end_with?('icons/export.svg')
    assert File.exist?(cmd.small_icon)
    assert_equal cmd.small_icon, cmd.large_icon
    refute_nil cmd.tooltip
    assert_equal 1, UI.menu('Extensions').items.size
  end

  def test_comando_exporta_e_mostra_resumo
    cmd = command
    Sketchup.active_model = Fakes.sample_cabinet_model
    UI.savepanel_result = File.join(@dir, 'meu_armario')
    cmd.invoke

    assert File.exist?(File.join(@dir, 'meu_armario.glb'))
    assert_equal 1, UI.messages.size
    assert_includes UI.messages[0], '72'
    title, _dir, suggested = UI.savepanel_calls[0]
    assert_equal Strings.t(:save_title), title
    assert suggested.end_with?('.glb'), suggested
    refute_includes suggested, '|'
    assert_equal '', Sketchup.status_text.to_s
  end

  def test_arquivo_existente_pergunta_antes_de_substituir
    cmd = command
    Sketchup.active_model = Fakes.sample_cabinet_model
    existente = File.join(@dir, 'a.glb')
    File.binwrite(existente, 'antigo')
    UI.savepanel_result = File.join(@dir, 'a') # o código acrescenta .glb

    UI.yesno_answer = IDNO
    cmd.invoke
    assert_equal 'antigo', File.binread(existente)
    assert_equal [MB_YESNO], UI.message_types
    assert_includes UI.messages[0], 'a.glb'

    UI.yesno_answer = IDYES
    cmd.invoke
    assert_equal 'glTF', File.binread(existente, 4)
    assert_equal [MB_YESNO, MB_YESNO, MB_OK], UI.message_types
  end

  def test_nome_com_glb_digitado_nao_pergunta_de_novo
    cmd = command
    Sketchup.active_model = Fakes.sample_cabinet_model
    File.binwrite(File.join(@dir, 'a.glb'), 'antigo')
    UI.savepanel_result = File.join(@dir, 'a.glb') # o diálogo do sistema já perguntou
    cmd.invoke
    assert_equal [MB_OK], UI.message_types
    assert_equal 'glTF', File.binread(File.join(@dir, 'a.glb'), 4)
  end

  def test_sem_modelo_ativo_diz_que_nao_ha_o_que_exportar
    cmd = command
    Sketchup.active_model = nil
    cmd.invoke
    assert_equal [Strings.t(:nothing_to_export)], UI.messages
    assert_empty UI.savepanel_calls
  end

  def test_barra_nunca_mostrada_e_exibida_na_primeira_vez
    UI::Toolbar.next_last_state = TB_NEVER_SHOWN
    load_all
    bar = UI::Toolbar.last_created
    assert bar.shown
    refute bar.restored
  end

  def test_barra_ja_conhecida_apenas_restaura_o_estado
    [TB_HIDDEN, TB_VISIBLE].each do |state|
      UI::Toolbar.next_last_state = state
      $file_loaded_registry.clear
      load_all
      bar = UI::Toolbar.last_created
      assert bar.restored
      refute bar.shown, "barra com estado #{state} não deveria ser forçada a aparecer"
    end
  end

  def test_comando_mantem_extensao_glb_existente
    cmd = command
    Sketchup.active_model = Fakes.sample_cabinet_model
    UI.savepanel_result = File.join(@dir, 'a.GLB')
    cmd.invoke
    assert File.exist?(File.join(@dir, 'a.GLB'))
    refute File.exist?(File.join(@dir, 'a.GLB.glb'))
  end

  def test_comando_cancelado_nao_faz_nada
    cmd = command
    Sketchup.active_model = Fakes.sample_cabinet_model
    UI.savepanel_result = nil
    cmd.invoke
    assert_empty UI.messages
    assert_empty Dir.children(@dir)
  end

  def test_comando_nada_para_exportar
    cmd = command
    Sketchup.active_model = Fakes.model([Fakes.edge])
    UI.savepanel_result = File.join(@dir, 'vazio')
    cmd.invoke
    assert_equal [Strings.t(:nothing_to_export)], UI.messages
    assert_empty Dir.children(@dir)
  end

  def test_comando_com_falha_mostra_mensagem_curta
    cmd = command
    Sketchup.active_model = Fakes.sample_cabinet_model
    UI.savepanel_result = File.join(@dir, 'nao_existe', 'x')
    out, = capture_io { cmd.invoke }
    assert_equal 1, UI.messages.size
    assert_includes UI.messages[0], 'Não foi possível exportar o modelo'
    refute_empty out, 'o backtrace deveria ir para o console Ruby'
    assert_equal '', Sketchup.status_text.to_s
  end

  def test_comando_lista_ate_cinco_avisos
    cmd = command
    mats = (1..8).map do |i|
      tex = Fakes.texture("t#{i}.png", 1.0, 1.0, bytes: Fakes.png_bytes, write_result: false)
      Fakes.material("M#{i}", rgb: [1, 2, 3], texture: tex)
    end
    faces = mats.each_with_index.map { |m, i| Fakes.face([[0, 0, i], [1, 0, i], [1, 1, i]], material: m) }
    Sketchup.active_model = Fakes.model(faces)
    UI.savepanel_result = File.join(@dir, 'avisos.glb')
    cmd.invoke
    msg = UI.messages[0]
    assert_includes msg, Strings.t(:warnings_header)
    assert_equal 5, (1..8).count { |i| msg.include?("\"M#{i}\"") }
  end
end
