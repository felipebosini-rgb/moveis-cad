# frozen_string_literal: true

require_relative 'test_helper'
require 'sketchup.rb'
require 'furniture_cad_exporter/strings'

class TestStrings < Minitest::Test
  Strings = FurnitureCad::SketchupExporter::Strings

  KEYS = %i[menu_export toolbar_name save_title exporting summary warnings_header
            nothing_to_export export_failed texture_failed too_deep loose_geometry overwrite_confirm default_file_name].freeze

  def with_locale(locale)
    Sketchup.define_singleton_method(:get_locale) { locale }
    yield
  ensure
    Sketchup.singleton_class.send(:remove_method, :get_locale)
  end

  def test_sem_get_locale_usa_portugues
    refute_respond_to Sketchup, :get_locale
    assert_equal 'Exportar para o Axiordos Arq', Strings.t(:menu_export)
  end

  def test_locale_pt_e_variantes
    %w[pt-BR pt-PT pt].each do |loc|
      with_locale(loc) { assert_equal 'Exportar para o Axiordos Arq', Strings.t(:menu_export) }
    end
  end

  def test_outro_idioma_usa_ingles
    with_locale('en-US') { assert_equal 'Export to Axiordos Arq', Strings.t(:menu_export) }
    with_locale('de') { assert_equal 'Export to Axiordos Arq', Strings.t(:menu_export) }
  end

  def test_todas_as_chaves_existem_nos_dois_idiomas
    KEYS.each do |key|
      assert Strings::TABLE[:pt].key?(key), "pt sem #{key}"
      assert Strings::TABLE[:en].key?(key), "en sem #{key}"
    end
  end

  def test_formatacao_com_argumentos
    assert_includes Strings.t(:texture_failed, 'Madeira'), '"Madeira"'
    texto = Strings.t(:summary, 12, 4, 48, 2, 1)
    %w[12 4 48 2 1].each { |n| assert_includes texto, n }
  end

  def test_chave_inexistente_levanta
    assert_raises(KeyError) { Strings.t(:nao_existe) }
  end
end
