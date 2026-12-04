# frozen_string_literal: true

# Carregador da extensão: só registra a SketchupExtension. O código fica em
# furniture_cad_exporter/main.rb, carregado pelo SketchUp quando a extensão
# está habilitada.

require 'sketchup.rb'
require 'extensions.rb'
require_relative 'furniture_cad_exporter/constants'

module FurnitureCad
  module SketchupExporter
    unless file_loaded?(__FILE__)
      extension = SketchupExtension.new("#{PRODUCT_NAME} – Exportador", 'furniture_cad_exporter/main')
      extension.version = EXPORTER_VERSION
      extension.description = 'Exporta o modelo (ou a seleção) para um arquivo .glb com malhas, ' \
                              'materiais, texturas, hierarquia e dados extras.'
      extension.creator = PRODUCT_NAME
      Sketchup.register_extension(extension, true)

      file_loaded(__FILE__)
    end
  end
end
