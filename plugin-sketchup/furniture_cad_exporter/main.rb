# frozen_string_literal: true

require_relative 'strings'
require_relative 'exporter'

module FurnitureCad
  module SketchupExporter
    def self.summary_message(summary)
      text = Strings.t(:summary, summary[:nodes], summary[:meshes], summary[:triangles],
                       summary[:materials], summary[:textures])
      warnings = summary[:warnings]
      return text if warnings.empty?

      shown = warnings.first(MAX_WARNINGS_SHOWN).map { |w| "- #{w}" }
      shown << "- (+#{warnings.size - MAX_WARNINGS_SHOWN})" if warnings.size > MAX_WARNINGS_SHOWN
      "#{text}\n\n#{Strings.t(:warnings_header)}\n#{shown.join("\n")}"
    end

    # Ação do botão/menu: pergunta o destino, exporta e mostra o resumo.
    def self.run_export_command
      model = ::Sketchup.active_model
      return ::UI.messagebox(Strings.t(:nothing_to_export)) if model.nil?

      directory = model.path.to_s.empty? ? '' : File.dirname(model.path)
      # No Windows o terceiro argumento aceita nome sugerido OU filtro, não os
      # dois; o nome sugerido com ".glb" é mais útil para quem usa.
      title = model.title.to_s.strip
      suggested = "#{title.empty? ? Strings.t(:default_file_name) : title}.glb"
      path = ::UI.savepanel(Strings.t(:save_title), directory, suggested)
      return if path.nil? || path.empty?

      # O diálogo do sistema só pergunta sobre substituir o nome que a pessoa
      # digitou; se acrescentamos o ".glb", a pergunta é nossa.
      appended = !path.downcase.end_with?('.glb')
      path += '.glb' if appended
      if appended && File.exist?(path)
        answer = ::UI.messagebox(Strings.t(:overwrite_confirm, File.basename(path)), ::MB_YESNO)
        return unless answer == ::IDYES
      end

      ::Sketchup.status_text = Strings.t(:exporting)
      summary = export(model, path)
      ::Sketchup.status_text = ''
      ::UI.messagebox(summary_message(summary))
    rescue NothingToExport
      ::Sketchup.status_text = ''
      ::UI.messagebox(Strings.t(:nothing_to_export))
    rescue StandardError => e
      ::Sketchup.status_text = ''
      puts "#{e.class}: #{e.message}"
      puts e.backtrace.join("\n") if e.backtrace
      ::UI.messagebox(Strings.t(:export_failed, e.message))
    end

    unless file_loaded?(__FILE__)
      icon = File.join(File.dirname(__FILE__), 'icons', 'export.svg')

      command = ::UI::Command.new(Strings.t(:menu_export)) { run_export_command }
      command.small_icon = icon
      command.large_icon = icon
      command.tooltip = Strings.t(:menu_export)
      command.status_bar_text = Strings.t(:menu_export)

      ::UI.menu('Extensions').add_item(command)

      toolbar = ::UI::Toolbar.new(Strings.t(:toolbar_name))
      toolbar.add_item(command)
      # Na primeira vez a barra aparece; depois vale a escolha da pessoa.
      if toolbar.get_last_state == ::TB_NEVER_SHOWN
        toolbar.show
      else
        toolbar.restore
      end

      file_loaded(__FILE__)
    end
  end
end
