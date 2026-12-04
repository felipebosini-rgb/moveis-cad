# frozen_string_literal: true

require 'json'
require 'securerandom'
require_relative 'constants'
require_relative 'scene'

module FurnitureCad
  module SketchupExporter
    # Converte uma Scene em bytes GLB (glTF 2.0 binário). Ruby puro, só stdlib.
    class GlbWriter
      GLB_MAGIC = 0x46546C67   # "glTF"
      CHUNK_JSON = 0x4E4F534A  # "JSON"
      CHUNK_BIN = 0x004E4942   # "BIN\0"

      FLOAT = 5126
      UNSIGNED_INT = 5125
      ARRAY_BUFFER = 34_962
      ELEMENT_ARRAY_BUFFER = 34_963

      IDENTITY = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0].freeze
      IDENTITY_TOLERANCE = 1e-9

      def initialize(scene)
        @scene = scene
      end

      # String ASCII-8BIT com o GLB completo.
      def to_bytes
        @bin = String.new(encoding: Encoding::ASCII_8BIT)
        @buffer_views = []
        @accessors = []

        doc = { 'asset' => asset_hash }
        images, textures = build_textures
        materials = @scene.materials.map { |m| material_hash(m) }
        meshes, mesh_map = build_meshes
        nodes = @scene.nodes.map { |n| node_hash(n, mesh_map) }

        doc['scene'] = 0
        doc['scenes'] = [scene_hash]
        put_unless_empty(doc, 'nodes', nodes)
        put_unless_empty(doc, 'meshes', meshes)
        put_unless_empty(doc, 'materials', materials)
        put_unless_empty(doc, 'textures', textures)
        put_unless_empty(doc, 'images', images)
        doc['samplers'] = [sampler_hash] unless textures.empty?
        put_unless_empty(doc, 'accessors', @accessors)
        put_unless_empty(doc, 'bufferViews', @buffer_views)
        doc['buffers'] = [{ 'byteLength' => @bin.bytesize }] unless @bin.empty?

        assemble(JSON.generate(clean(doc)))
      end

      # Grava em um temporário de nome único ao lado do destino e renomeia, para
      # nunca truncar o destino nem pisar em arquivo de outra pessoa.
      def write(path)
        bytes = to_bytes
        tmp = "#{path}.#{Process.pid}.#{SecureRandom.hex(4)}.tmp"
        begin
          File.binwrite(tmp, bytes)
          File.rename(tmp, path)
        rescue StandardError
          File.delete(tmp) if File.exist?(tmp)
          raise
        end
        path
      end

      private

      def asset_hash
        extras = { 'schema_version' => SCHEMA_VERSION }.merge(@scene.asset_extras || {})
        {
          'version' => '2.0',
          'generator' => "FurnitureCad SketchUp Exporter #{EXPORTER_VERSION}",
          'extras' => { EXTRAS_KEY => extras }
        }
      end

      def scene_hash
        h = {}
        h['nodes'] = @scene.root_indices.dup unless @scene.root_indices.empty?
        h
      end

      def sampler_hash
        { 'magFilter' => 9729, 'minFilter' => 9987, 'wrapS' => 10_497, 'wrapT' => 10_497 }
      end

      # O JSON do glTF precisa ser UTF-8 válido: troca bytes inválidos por U+FFFD,
      # em textos e em chaves, em qualquer profundidade.
      def clean(value)
        case value
        when String then clean_string(value)
        when Hash then value.each_with_object({}) { |(k, v), h| h[clean(k)] = clean(v) }
        when Array then value.map { |v| clean(v) }
        else value
        end
      end

      def clean_string(text)
        text = text.encode('UTF-8', invalid: :replace, undef: :replace) unless text.encoding == Encoding::UTF_8
        text.scrub
      end

      def put_unless_empty(doc, key, value)
        doc[key] = value unless value.nil? || value.empty?
      end

      def wrap_extras(hash)
        return nil if hash.nil? || hash.empty?

        { EXTRAS_KEY => hash }
      end

      def set_extras(target, hash)
        wrapped = wrap_extras(hash)
        target['extras'] = wrapped if wrapped
      end

      # ---- buffer ----

      def pad_bin
        @bin << ("\0".b * ((4 - @bin.bytesize % 4) % 4))
      end

      # Adiciona dados ao BIN em um bufferView alinhado em 4 bytes.
      def add_buffer_view(data, target)
        pad_bin
        view = { 'buffer' => 0, 'byteOffset' => @bin.bytesize, 'byteLength' => data.bytesize }
        view['target'] = target if target
        @bin << data.b
        pad_bin
        @buffer_views << view
        @buffer_views.size - 1
      end

      def add_accessor(view_index, component_type, count, type, min_max = nil)
        acc = { 'bufferView' => view_index, 'componentType' => component_type,
                'count' => count, 'type' => type }
        if min_max
          acc['min'] = min_max[0]
          acc['max'] = min_max[1]
        end
        @accessors << acc
        @accessors.size - 1
      end

      # ---- texturas ----

      def build_textures
        images = []
        textures = []
        @scene.textures.each_with_index do |tex, i|
          view = add_buffer_view(tex.bytes, nil)
          img = { 'bufferView' => view, 'mimeType' => tex.mime_type }
          img['name'] = tex.name if tex.name && !tex.name.empty?
          images << img
          textures << { 'sampler' => 0, 'source' => i }
        end
        [images, textures]
      end

      # ---- materiais ----

      def material_hash(mat)
        r, g, b, a = mat.base_color
        textured = !mat.texture_index.nil?
        pbr = {
          'baseColorFactor' => textured ? [1.0, 1.0, 1.0, a] : [r, g, b, a],
          'metallicFactor' => 0.0,
          'roughnessFactor' => 0.8
        }
        pbr['baseColorTexture'] = { 'index' => mat.texture_index } if textured
        h = { 'pbrMetallicRoughness' => pbr, 'doubleSided' => true }
        h['name'] = mat.name if mat.name
        h['alphaMode'] = 'BLEND' if a < 1.0
        set_extras(h, mat.extras)
        h
      end

      # ---- malhas ----

      # Devolve [meshes_gltf, mapa índice_da_cena -> índice_gltf (ou nil se descartada)].
      def build_meshes
        meshes = []
        map = {}
        @scene.meshes.each_with_index do |mesh, i|
          prims = mesh.primitives.map { |p| primitive_hash(p) }.compact
          next if prims.empty?

          h = { 'primitives' => prims }
          h['name'] = mesh.name if mesh.name
          meshes << h
          map[i] = meshes.size - 1
        end
        [meshes, map]
      end

      def primitive_hash(prim)
        triangle_count = prim.indices.size / 3
        vertex_count = prim.positions.size / 3
        return nil if triangle_count.zero? || vertex_count.zero?

        attributes = {}
        attributes['POSITION'] = vec_accessor(prim.positions, 'VEC3', vertex_count, true)
        if prim.normals && prim.normals.size == prim.positions.size
          attributes['NORMAL'] = vec_accessor(prim.normals, 'VEC3', vertex_count, false)
        end
        if prim.uvs && prim.uvs.size == vertex_count * 2
          attributes['TEXCOORD_0'] = vec_accessor(prim.uvs, 'VEC2', vertex_count, false)
        end

        indices = prim.indices.first(triangle_count * 3)
        view = add_buffer_view(indices.pack('V*'), ELEMENT_ARRAY_BUFFER)
        h = {
          'attributes' => attributes,
          'indices' => add_accessor(view, UNSIGNED_INT, indices.size, 'SCALAR'),
          'mode' => 4
        }
        h['material'] = prim.material_index if prim.material_index
        set_extras(h, prim.extras)
        h
      end

      def vec_accessor(values, type, count, with_bounds)
        packed = values.pack('e*')
        min_max = with_bounds ? bounds_of(packed.unpack('e*'), type == 'VEC3' ? 3 : 2) : nil
        view = add_buffer_view(packed, ARRAY_BUFFER)
        add_accessor(view, FLOAT, count, type, min_max)
      end

      # min/max calculados sobre os valores já arredondados para float32,
      # como o validador exige.
      def bounds_of(floats, width)
        min = Array.new(width) { Float::INFINITY }
        max = Array.new(width) { -Float::INFINITY }
        floats.each_slice(width) do |v|
          width.times do |k|
            min[k] = v[k] if v[k] < min[k]
            max[k] = v[k] if v[k] > max[k]
          end
        end
        [min, max]
      end

      # ---- nós ----

      def node_hash(node, mesh_map)
        h = {}
        h['name'] = node.name if node.name
        mesh = node.mesh_index && mesh_map[node.mesh_index]
        h['mesh'] = mesh if mesh
        h['children'] = node.children.dup unless node.children.nil? || node.children.empty?
        h['matrix'] = node.matrix.map(&:to_f) if node.matrix && !identity?(node.matrix)
        set_extras(h, node.extras)
        h
      end

      def identity?(matrix)
        matrix.each_with_index.all? { |v, i| (v - IDENTITY[i]).abs <= IDENTITY_TOLERANCE }
      end

      # ---- GLB ----

      def assemble(json_text)
        json = json_text.b
        json << (' '.b * ((4 - json.bytesize % 4) % 4))
        pad_bin
        has_bin = !@bin.empty?

        total = 12 + 8 + json.bytesize
        total += 8 + @bin.bytesize if has_bin

        out = String.new(encoding: Encoding::ASCII_8BIT)
        out << [GLB_MAGIC, 2, total].pack('V3')
        out << [json.bytesize, CHUNK_JSON].pack('V2') << json
        out << [@bin.bytesize, CHUNK_BIN].pack('V2') << @bin if has_bin
        out
      end
    end
  end
end
