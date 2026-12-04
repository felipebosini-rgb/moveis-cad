# frozen_string_literal: true

module FurnitureCad
  module SketchupExporter
    # Tabela única de textos da interface. Português é o padrão; inglês é usado
    # quando o SketchUp informa um idioma que não começa com "pt".
    module Strings
      TABLE = {
        pt: {
          menu_export: 'Exportar para o Axiordos Arq',
          toolbar_name: 'Axiordos Arq',
          save_title: 'Exportar para o Axiordos Arq',
          default_file_name: 'modelo',
          overwrite_confirm: 'O arquivo "%s" já existe. Deseja substituí-lo?',
          exporting: 'Exportando o modelo...',
          summary: "Exportação concluída.\n\nObjetos: %d\nMalhas: %d\nTriângulos: %d\nMateriais: %d\nTexturas: %d",
          warnings_header: 'Avisos:',
          nothing_to_export: 'Não há nada para exportar: o modelo (ou a seleção) não tem faces visíveis.',
          export_failed: "Não foi possível exportar o modelo.\n\n%s",
          loose_geometry: 'Geometria solta',
          texture_failed: 'Não foi possível exportar a textura do material "%s"; foi usada só a cor.',
          too_deep: 'Hierarquia muito profunda: grupos aninhados abaixo do nível %d foram ignorados.'
        },
        en: {
          menu_export: 'Export to Axiordos Arq',
          toolbar_name: 'Axiordos Arq',
          save_title: 'Export to Axiordos Arq',
          default_file_name: 'model',
          overwrite_confirm: 'The file "%s" already exists. Replace it?',
          exporting: 'Exporting the model...',
          summary: "Export finished.\n\nObjects: %d\nMeshes: %d\nTriangles: %d\nMaterials: %d\nTextures: %d",
          warnings_header: 'Warnings:',
          nothing_to_export: 'Nothing to export: the model (or the selection) has no visible faces.',
          export_failed: "Could not export the model.\n\n%s",
          loose_geometry: 'Loose geometry',
          texture_failed: 'Could not export the texture of material "%s"; only its color was used.',
          too_deep: 'Hierarchy too deep: nested groups below level %d were ignored.'
        }
      }.freeze

      def self.locale
        return :pt unless defined?(::Sketchup) && ::Sketchup.respond_to?(:get_locale)

        ::Sketchup.get_locale.to_s.downcase.start_with?('pt') ? :pt : :en
      end

      def self.t(key, *args)
        text = TABLE[locale][key] || TABLE[:pt].fetch(key)
        args.empty? ? text : format(text, *args)
      end
    end
  end
end
