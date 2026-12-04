# frozen_string_literal: true

module FurnitureCad
  module SketchupExporter
    # Chave única sob a qual ficam todos os nossos dados em `extras`.
    EXTRAS_KEY = 'furniture_cad'
    SCHEMA_VERSION = 1
    # Nome visível provisório do produto.
    PRODUCT_NAME = 'Axiordos Arq'
    EXPORTER_VERSION = '0.1.0'
    # Uma polegada em metros.
    INCH_TO_M = 0.0254
    # Máximo de avisos listados na caixa de resumo.
    MAX_WARNINGS_SHOWN = 5
  end
end
