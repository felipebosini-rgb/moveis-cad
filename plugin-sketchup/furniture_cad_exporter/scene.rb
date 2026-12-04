# frozen_string_literal: true

module FurnitureCad
  module SketchupExporter
    # Cena neutra: objetos Ruby simples, sem nenhuma dependência do SketchUp.
    # Tudo aqui já está em metros, Y para cima. Os hashes `extras` guardam o
    # conteúdo que vai sob `extras.furniture_cad` (o escritor cuida do invólucro).

    Scene = Struct.new(:nodes, :root_indices, :meshes, :materials, :textures,
                       :asset_extras, :warnings, keyword_init: true) do
      def initialize(**kwargs)
        super(**{ nodes: [], root_indices: [], meshes: [], materials: [],
                  textures: [], asset_extras: {}, warnings: [] }.merge(kwargs))
      end
    end

    # matrix: 16 floats em ordem coluna-maior (glTF), ou nil para identidade.
    Node = Struct.new(:name, :matrix, :mesh_index, :children, :extras, keyword_init: true) do
      def initialize(**kwargs)
        super(**{ name: nil, matrix: nil, mesh_index: nil, children: [], extras: {} }.merge(kwargs))
      end
    end

    Mesh = Struct.new(:name, :primitives, keyword_init: true) do
      def initialize(**kwargs)
        super(**{ name: nil, primitives: [] }.merge(kwargs))
      end
    end

    # positions/normals: Array plano de floats (3 por vértice).
    # uvs: Array plano (2 por vértice) ou nil. indices: inteiros (triângulos).
    Primitive = Struct.new(:positions, :normals, :uvs, :indices, :material_index, :extras,
                           keyword_init: true) do
      def initialize(**kwargs)
        super(**{ positions: [], normals: nil, uvs: nil, indices: [],
                  material_index: nil, extras: {} }.merge(kwargs))
      end
    end

    # base_color: [r, g, b, a], com r, g, b em espaço LINEAR (0..1).
    Material = Struct.new(:name, :base_color, :texture_index, :extras, keyword_init: true) do
      def initialize(**kwargs)
        super(**{ name: nil, base_color: [1.0, 1.0, 1.0, 1.0], texture_index: nil,
                  extras: {} }.merge(kwargs))
      end
    end

    # mime_type: 'image/png' ou 'image/jpeg'.
    Texture = Struct.new(:name, :mime_type, :bytes, keyword_init: true)
  end
end
