# frozen_string_literal: true

require 'tmpdir'
require 'fileutils'
require_relative 'constants'
require_relative 'scene'
require_relative 'coords'
require_relative 'strings'
require_relative 'scene_reader'
require_relative 'glb_writer'

module FurnitureCad
  module SketchupExporter
    # Levantada quando o modelo (ou a seleção) não tem nenhuma face visível.
    class NothingToExport < StandardError; end

    # Exporta o modelo (ou a seleção) para um único .glb em `path`.
    # Não usa a interface do SketchUp. Devolve o resumo:
    # { nodes:, meshes:, triangles:, materials:, textures:, warnings: [...] }.
    def self.export(model, path)
      tmp_dir = Dir.mktmpdir('furniture_cad', temp_base)
      begin
        scene = SceneReader.new(model, tmp_dir: tmp_dir).read
        raise NothingToExport, Strings.t(:nothing_to_export) if SceneReader.nothing_to_export?(scene)

        GlbWriter.new(scene).write(path)
        summarize(scene)
      ensure
        remove_quietly(tmp_dir)
      end
    end

    # Base dos temporários: a pasta temporária do SketchUp, quando existe.
    def self.temp_base
      base = ::Sketchup.respond_to?(:temp_dir) ? ::Sketchup.temp_dir.to_s : ''
      base.empty? || !File.directory?(base) ? Dir.tmpdir : base
    end

    # A limpeza nunca pode transformar sucesso em erro nem esconder a exceção
    # original (esta rotina roda dentro de um `ensure`).
    def self.remove_quietly(dir)
      FileUtils.remove_entry(dir, true) if File.exist?(dir)
    rescue StandardError
      nil
    end

    def self.summarize(scene)
      meshes = scene.meshes.select { |m| m.primitives.any? { |p| !p.indices.empty? } }
      {
        nodes: scene.nodes.size,
        meshes: meshes.size,
        triangles: meshes.inject(0) { |sum, m| sum + m.primitives.inject(0) { |s, p| s + p.indices.size / 3 } },
        materials: scene.materials.size,
        textures: scene.textures.size,
        warnings: scene.warnings.dup
      }
    end
  end
end
