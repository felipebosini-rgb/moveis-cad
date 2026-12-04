# frozen_string_literal: true

require_relative 'constants'
require_relative 'scene'
require_relative 'coords'
require_relative 'strings'

module FurnitureCad
  module SketchupExporter
    # Única parte do plugin que conversa com a API do SketchUp. Lê o modelo
    # (somente leitura) e devolve uma Scene neutra. Nunca altera o modelo.
    class SceneReader
      MAX_DEPTH = 64
      LENGTH_UNITS = %w[in ft mm cm m yd].freeze # índice = LengthUnit do SketchUp
      MAX_FOLDER_DEPTH = 64
      PNG_MAGIC = "\x89PNG".b.freeze
      JPEG_MAGIC = "\xFF\xD8\xFF".b.freeze
      DYNAMIC_DICTIONARY = 'dynamic_attributes'
      MM_PER_INCH = 25.4
      COLORIZED_MATERIAL_TYPE = 2

      # model: Sketchup::Model (ou dublê). tmp_dir: onde gravar as texturas.
      def initialize(model, tmp_dir:)
        @model = model
        @tmp_dir = tmp_dir
      end

      # true quando nenhuma malha tem triângulos.
      def self.nothing_to_export?(scene)
        scene.meshes.none? { |mesh| mesh.primitives.any? { |prim| !prim.indices.empty? } }
      end

      def read
        @scene = Scene.new
        # Caches por definição, com o próprio objeto (identidade) como chave.
        @definition_info = {}.compare_by_identity
        @mesh_cache = {}.compare_by_identity
        @material_entries = {}
        @texture_files = 0
        @depth_warned = false

        selection = @model.selection
        scoped = !selection.empty?
        entities = scoped ? selection.to_a : @model.entities.to_a
        @scene.asset_extras = asset_extras(scoped ? 'selection' : 'model')
        read_scope(entities)
        @scene
      end

      private

      def asset_extras(scope)
        {
          'exporter_version' => EXPORTER_VERSION,
          'sketchup_version' => ::Sketchup.version.to_s,
          'model_units' => LENGTH_UNITS[@model.options['UnitsOptions']['LengthUnit']] || 'in',
          'model_name' => @model.title.to_s,
          'scope' => scope
        }
      end

      # ---- visibilidade e tipos ----

      def visible?(entity)
        return false if entity.hidden?

        layer_visible?(entity.layer)
      end

      # A etiqueta e todas as pastas de etiquetas acima dela (SketchUp 2021+)
      # precisam estar visíveis.
      def layer_visible?(layer)
        return true if layer.nil?
        return false unless layer.visible?

        folder = layer.respond_to?(:folder) ? layer.folder : nil
        depth = 0
        while folder && depth < MAX_FOLDER_DEPTH
          return false unless folder.visible?

          folder = folder.respond_to?(:folder) ? folder.folder : nil
          depth += 1
        end
        true
      end

      def visible_faces(entities)
        entities.select { |e| e.is_a?(::Sketchup::Face) && visible?(e) }
      end

      def visible_instances(entities)
        entities.select do |e|
          (e.is_a?(::Sketchup::Group) || e.is_a?(::Sketchup::ComponentInstance)) && visible?(e)
        end
      end

      # ---- escopo e nós ----

      def read_scope(entities)
        visible_instances(entities).each do |instance|
          index = build_instance(instance, nil, 1)
          @scene.root_indices << index if index
        end

        mesh_index = build_mesh(visible_faces(entities), Strings.t(:loose_geometry), nil, nil)
        return unless mesh_index

        @scene.nodes << Node.new(name: Strings.t(:loose_geometry), mesh_index: mesh_index,
                                 extras: { 'kind' => 'loose_geometry' })
        @scene.root_indices << @scene.nodes.size - 1
      end

      # Devolve o índice do nó criado, ou nil se parou por profundidade.
      # bake: nil, ou a matriz glTF acumulada que deve ser embutida nos vértices
      # (quando um ancestral tem matriz que o glTF não aceita como `matrix`).
      def build_instance(entity, inherited, depth, bake = nil)
        if depth > MAX_DEPTH
          unless @depth_warned
            @scene.warnings << Strings.t(:too_deep, MAX_DEPTH)
            @depth_warned = true
          end
          return nil
        end

        definition = entity.definition
        info = definition_info(definition)
        # A cor do componente vale para tudo que está dentro e não tem cor própria.
        effective = entity.material || inherited

        su_matrix = entity.transformation.to_a
        gltf_matrix = Coords.matrix(su_matrix)
        # Cisalhamento (ou ancestral cisalhado): a transformação vai nos vértices
        # e o nó fica sem matriz.
        child_bake = if bake
                       Coords.multiply(bake, gltf_matrix)
                     elsif !Coords.trs?(su_matrix)
                       gltf_matrix
                     end

        node = Node.new(
          name: node_name(entity, definition),
          matrix: child_bake ? nil : gltf_matrix,
          mesh_index: definition_mesh(definition, info, effective, child_bake),
          extras: node_extras(entity, definition)
        )
        @scene.nodes << node
        index = @scene.nodes.size - 1

        info[:children].each do |child|
          child_index = build_instance(child, effective, depth + 1, child_bake)
          node.children << child_index if child_index
        end
        index
      end

      # Faces e instâncias filhas visíveis de uma definição, lidas uma vez só.
      def definition_info(definition)
        @definition_info[definition] ||= begin
          contents = definition.entities.to_a
          faces = visible_faces(contents)
          {
            faces: faces,
            children: visible_instances(contents),
            # O herdado só afeta a malha se alguma face não tem frente ou verso próprio.
            depends_on_inherited: faces.any? { |f| f.material.nil? || f.back_material.nil? }
          }
        end
      end

      def node_name(entity, definition)
        name = entity.name.to_s
        name.empty? ? definition.name.to_s : name
      end

      def node_extras(entity, definition)
        bounds = definition.bounds
        extras = {
          'kind' => entity.is_a?(::Sketchup::Group) ? 'group' : 'component',
          'definition_name' => definition.name.to_s,
          'instance_name' => entity.name.to_s,
          'persistent_id' => entity.persistent_id,
          'tag' => entity.layer ? entity.layer.name.to_s : '',
          'bbox_mm' => [bounds.width, bounds.height, bounds.depth].map { |v| (v * MM_PER_INCH).round(3) }
        }
        dynamic = dynamic_attributes(entity, definition)
        extras['dynamic_attributes'] = dynamic unless dynamic.empty?
        extras
      end

      # Pares escalares do dicionário dynamic_attributes; os da instância
      # valem mais que os da definição. Chaves com "_" ficam de fora, menos "_name".
      def dynamic_attributes(entity, definition)
        attrs = {}
        [definition, entity].each do |source|
          dict = source.attribute_dictionary(DYNAMIC_DICTIONARY)
          next unless dict

          dict.each do |key, value|
            key = key.to_s
            next if key.start_with?('_') && key != '_name'

            # Length (valor com unidade) não é Numeric: grava como Float, em polegadas.
            value = value.to_f if value.class.name == 'Length'
            next unless exportable_scalar?(value)

            attrs[key] = value
          end
        end
        attrs
      end

      def exportable_scalar?(value)
        return value.finite? if value.is_a?(Float)

        value.is_a?(String) || value.is_a?(Numeric) || value == true || value == false
      end

      # ---- malhas ----

      # Malhas são reaproveitadas entre cópias da mesma definição. O material
      # herdado só entra na chave se alguma face depende dele. Malhas com
      # transformação embutida são exclusivas da instância e não entram no cache.
      def definition_mesh(definition, info, inherited, bake)
        faces = info[:faces]
        return nil if faces.empty?
        return build_mesh(faces, definition.name.to_s, inherited, bake) if bake

        inherited_key = info[:depends_on_inherited] && inherited ? inherited.name : nil
        per_definition = (@mesh_cache[definition] ||= {})
        return per_definition[inherited_key] if per_definition.key?(inherited_key)

        per_definition[inherited_key] = build_mesh(faces, definition.name.to_s, inherited, nil)
      end

      # Devolve o índice da malha criada, ou nil se não houver triângulos.
      def build_mesh(faces, name, inherited, bake)
        primitives = {}
        faces.each do |face|
          front = face.material || inherited
          back = face.back_material || inherited
          key = [front && front.name, back && back.name]
          primitives[key] ||= new_primitive(front, back)
          add_face(primitives[key], face, front, face.material.nil?)
        end

        list = primitives.values.reject { |p| p.indices.empty? }
        return nil if list.empty?

        list.each { |prim| bake_transform(prim, bake) } if bake
        @scene.meshes << Mesh.new(name: name, primitives: list)
        @scene.meshes.size - 1
      end

      # Embute a matriz nos vértices: posições pela matriz, normais pela inversa
      # transposta. Com determinante negativo, inverte o sentido dos triângulos
      # (o nó não faz isso por nós, pois ficou sem matriz).
      def bake_transform(prim, matrix)
        prim.positions = prim.positions.each_slice(3).flat_map { |p| Coords.transform_point(matrix, p) }
        prim.normals = prim.normals.each_slice(3).flat_map { |n| Coords.transform_normal(matrix, n) }
        return unless Coords.determinant3(matrix).negative?

        prim.indices = prim.indices.each_slice(3).flat_map { |a, b, c| [a, c, b] }
      end

      def new_primitive(front, back)
        prim = Primitive.new
        if front
          entry = material_entry(front)
          prim.material_index = entry[:index]
          prim.uvs = [] if entry[:texture]
        end
        # O verso só entra pelo nome: não vira material nem textura no arquivo.
        prim.extras['back_material'] = back.name if back && (front.nil? || back.name != front.name)
        prim.normals = []
        prim
      end

      def add_face(prim, face, front, inherited_material)
        mesh = face.mesh(5) # 1 = UVQ da frente, 4 = normais
        entry = front ? material_entry(front) : nil
        tex = entry && entry[:texture]
        remap = {}

        mesh.polygons.each do |polygon|
          ids = polygon.map(&:abs)
          next if ids.size < 3

          ids.each do |id|
            next if remap.key?(id)

            remap[id] = prim.positions.size / 3
            add_vertex(prim, mesh, id, tex, inherited_material)
          end
          (1...ids.size - 1).each do |k|
            prim.indices.push(remap[ids[0]], remap[ids[k]], remap[ids[k + 1]])
          end
        end
      end

      def add_vertex(prim, mesh, id, tex, inherited_material)
        p = mesh.point_at(id)
        prim.positions.concat(Coords.point(p.x, p.y, p.z))
        n = mesh.normal_at(id)
        prim.normals.concat(Coords.vector(n.x, n.y, n.z))
        return unless tex && prim.uvs

        uvq = mesh.uv_at(id, true)
        q = uvq.z.zero? ? 1.0 : uvq.z
        u = uvq.x / q
        v = uvq.y / q
        if inherited_material
          # Sem material próprio, a malha devolve UV em polegadas.
          u /= tex.width
          v /= tex.height
        end
        prim.uvs.push(u, 1.0 - v)
      end

      # ---- materiais e texturas ----

      # Registra o material (uma vez por nome) e devolve { index:, texture: }.
      def material_entry(material)
        @material_entries[material.name] ||= create_material(material)
      end

      def create_material(material)
        extras = { 'name' => material.name.to_s, 'display_name' => material.display_name.to_s }
        su_texture = material.texture
        texture_index = su_texture ? export_texture(material, su_texture) : nil
        if texture_index
          extras['texture_size_mm'] = [su_texture.width, su_texture.height].map { |v| (v * MM_PER_INCH).round(3) }
          extras['colorized'] = (material.materialType == COLORIZED_MATERIAL_TYPE)
        end

        c = material.color
        base_color = [Coords.srgb_to_linear(c.red), Coords.srgb_to_linear(c.green),
                      Coords.srgb_to_linear(c.blue), material.alpha.to_f]
        @scene.materials << Material.new(name: material.name.to_s, base_color: base_color,
                                         texture_index: texture_index, extras: extras)
        { index: @scene.materials.size - 1, texture: texture_index ? su_texture : nil }
      end

      # Grava a textura em tmp_dir e devolve o índice em scene.textures, ou nil
      # (com aviso) se a gravação falhar. O formato do arquivo gravado é
      # decidido pelos bytes, não pela extensão pedida.
      def export_texture(material, su_texture)
        extension = su_texture.filename.to_s =~ /\.jpe?g\z/i ? 'jpg' : 'png'
        @texture_files += 1
        path = File.join(@tmp_dir, "texture_#{@texture_files}.#{extension}")

        written = su_texture.write(path, material.materialType == COLORIZED_MATERIAL_TYPE)
        raise IOError, 'texture write failed' unless written && File.file?(path)

        bytes = File.binread(path)
        mime_type = image_mime_type(bytes)
        raise IOError, 'unsupported or empty texture file' unless mime_type

        @scene.textures << Texture.new(name: material.name.to_s, mime_type: mime_type, bytes: bytes)
        @scene.textures.size - 1
      rescue StandardError
        @scene.warnings << Strings.t(:texture_failed, material.name.to_s)
        nil
      end

      def image_mime_type(bytes)
        head = bytes.byteslice(0, 4).to_s.b
        return 'image/png' if head == PNG_MAGIC
        return 'image/jpeg' if head.byteslice(0, 3) == JPEG_MAGIC

        nil
      end
    end
  end
end
