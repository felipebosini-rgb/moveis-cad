# frozen_string_literal: true

# Dublês mínimos da API Ruby do SketchUp, só o que o exportador usa.
# Imitam a API real: PolygonMesh com índices 1-based (possivelmente negativos),
# Transformation#to_a em ordem coluna-maior, Face#mesh com máscara de flags etc.
# Este arquivo também é o que `require 'sketchup.rb'` encontra nos testes.

require_relative '../matrix_helper'

# Imita a classe Length do SketchUp: não é Numeric, mas responde a to_f (polegadas).
class Length
  def initialize(inches)
    @inches = inches
  end

  def to_f
    @inches
  end
end

module Geom
  class Point3d
    attr_reader :x, :y, :z

    def initialize(x = 0.0, y = 0.0, z = 0.0)
      @x = x.to_f
      @y = y.to_f
      @z = z.to_f
    end

    def to_a
      [@x, @y, @z]
    end
  end

  class Vector3d
    attr_reader :x, :y, :z

    def initialize(x = 0.0, y = 0.0, z = 0.0)
      @x = x.to_f
      @y = y.to_f
      @z = z.to_f
    end

    def to_a
      [@x, @y, @z]
    end
  end

  class Transformation
    def initialize(array = MatrixHelper::IDENTITY)
      @m = array.map(&:to_f)
    end

    def self.translation(v)
      new(MatrixHelper.translation(*v.to_a))
    end

    def self.scaling(sx, sy, sz)
      new(MatrixHelper.scaling(sx, sy, sz))
    end

    def self.rotation_z(degrees)
      new(MatrixHelper.rotation_z(degrees))
    end

    def *(other)
      Transformation.new(MatrixHelper.multiply(@m, other.to_a))
    end

    def to_a
      @m.dup
    end
  end

  # Malha de uma face. Índices dos pontos são 1-based; `polygons` pode trazer
  # índices negativos (aresta oculta), como na API real.
  class PolygonMesh
    attr_reader :polygons

    def initialize(flags:, points:, polygons:, uvs:, normals:)
      @flags = flags
      @points = points
      @polygons = polygons
      @uvs = uvs
      @normals = normals
    end

    def point_at(index)
      check_index(index)
      @points[index - 1]
    end

    # Ponto UVQ: u = x/z, v = y/z.
    def uv_at(index, front)
      raise ArgumentError, 'uv_at: malha criada sem UVQ da frente (flag 1)' unless (@flags & 1) != 0 && front

      check_index(index)
      @uvs[index - 1]
    end

    def normal_at(index)
      raise ArgumentError, 'normal_at: malha criada sem normais (flag 4)' unless (@flags & 4) != 0

      check_index(index)
      @normals[index - 1]
    end

    private

    def check_index(index)
      raise IndexError, "índice de PolygonMesh é 1-based: #{index}" if index < 1 || index > @points.size
    end
  end
end

module Sketchup
  def self.version
    '24.0.554'
  end

  def self.active_model
    @active_model
  end

  def self.active_model=(model)
    @active_model = model
  end

  def self.registered_extensions
    @registered_extensions ||= []
  end

  def self.register_extension(extension, load_at_start)
    registered_extensions << [extension, load_at_start]
    true
  end

  # Pasta de etiquetas (SketchUp 2021+): pode estar dentro de outra pasta.
  class LayerFolder
    attr_reader :name, :folder

    def initialize(name, visible: true, folder: nil)
      @name = name
      @visible = visible
      @folder = folder
    end

    def visible?
      @visible
    end
  end

  class Layer
    attr_reader :name, :folder

    def initialize(name, visible: true, folder: nil)
      @name = name
      @visible = visible
      @folder = folder
    end

    def visible?
      @visible
    end
  end

  # Etiqueta de versão antiga do SketchUp: não responde a `folder`.
  class LegacyLayer
    attr_reader :name

    def initialize(name, visible: true)
      @name = name
      @visible = visible
    end

    def visible?
      @visible
    end
  end

  DEFAULT_LAYER = Layer.new('Layer0')

  class Entity
    @@next_id = 1000

    attr_reader :persistent_id
    attr_accessor :layer

    def initialize(hidden: false, layer: nil, attributes: {})
      @@next_id += 1
      @persistent_id = @@next_id
      @hidden = hidden
      @layer = layer || DEFAULT_LAYER
      @attributes = attributes
    end

    def hidden?
      @hidden
    end

    def attribute_dictionary(name)
      @attributes[name]
    end
  end

  class Edge < Entity
  end

  class Face < Entity
    attr_reader :material, :back_material

    # points: [[x, y, z], ...] em polegadas. uvs: [[u, v] ou [u, v, q], ...] por
    # ponto; devolvidos "como estão" por uv_at (o dublê não sabe se a face é
    # pintada ou herdada; o teste escolhe os valores).
    def initialize(points, material: nil, back_material: nil, uvs: nil, **opts)
      super(**opts)
      raise ArgumentError, 'face precisa de 3 pontos' if points.size < 3

      @points = points.map { |p| Geom::Point3d.new(*p) }
      @material = material
      @back_material = back_material
      @uvs = uvs
    end

    def normal
      # Regra da mão direita (método de Newell).
      nx = ny = nz = 0.0
      @points.each_with_index do |a, i|
        b = @points[(i + 1) % @points.size]
        nx += (a.y - b.y) * (a.z + b.z)
        ny += (a.z - b.z) * (a.x + b.x)
        nz += (a.x - b.x) * (a.y + b.y)
      end
      len = Math.sqrt(nx * nx + ny * ny + nz * nz)
      Geom::Vector3d.new(nx / len, ny / len, nz / len)
    end

    # flags: 1 = UVQ da frente, 2 = UVQ do verso, 4 = normais.
    def mesh(flags = 0)
      # Triângulos em leque. Como na API real, o sinal negativo marca aresta
      # oculta: a diagonal do leque (exceto no último triângulo).
      polygons = (2...@points.size).map do |i|
        i + 1 < @points.size ? [1, i, -(i + 1)] : [1, i, i + 1]
      end
      uvs = @points.each_index.map do |i|
        u, v, q = (@uvs && @uvs[i]) || [0.0, 0.0]
        Geom::Point3d.new(u, v, q || 1.0)
      end
      normals = Array.new(@points.size) { normal }
      Geom::PolygonMesh.new(flags: flags, points: @points, polygons: polygons, uvs: uvs, normals: normals)
    end

    attr_reader :points
  end

  Bounds = Struct.new(:width, :height, :depth)

  class ComponentDefinition < Entity
    attr_reader :name, :entities_calls

    def initialize(name, entities, bounds: nil, **opts)
      super(**opts)
      @name = name
      @entities = entities
      @bounds = bounds
      @entities_calls = 0
    end

    # Conta as leituras, para os testes de cache por definição.
    def entities
      @entities_calls += 1
      @entities
    end

    # Caixa envolvente local (largura = X, altura = Y, profundidade = Z), em polegadas.
    def bounds
      @bounds || compute_bounds
    end

    private

    def compute_bounds
      pts = collect_points(@entities, MatrixHelper::IDENTITY)
      return Bounds.new(0.0, 0.0, 0.0) if pts.empty?

      ext = [0, 1, 2].map { |k| pts.map { |p| p[k] } }
      Bounds.new(*ext.map { |vals| vals.max - vals.min })
    end

    def collect_points(entities, matrix)
      entities.flat_map do |e|
        case e
        when Face then e.points.map { |p| MatrixHelper.apply(matrix, p.to_a) }
        when Group, ComponentInstance
          collect_points(e.definition.instance_variable_get(:@entities), MatrixHelper.multiply(matrix, e.transformation.to_a))
        else []
        end
      end
    end
  end

  class Instance < Entity
    attr_reader :definition, :transformation, :material, :name

    def initialize(definition, transformation: Geom::Transformation.new, material: nil, name: '', **opts)
      super(**opts)
      @definition = definition
      @transformation = transformation
      @material = material
      @name = name
    end
  end

  class Group < Instance
  end

  class ComponentInstance < Instance
  end

  class Texture
    attr_reader :filename, :width, :height, :writes

    # write_result: valor devolvido por #write (false simula falha).
    def initialize(filename, width, height, bytes:, write_result: true, raise_on_write: false)
      @filename = filename
      @width = width
      @height = height
      @bytes = bytes
      @write_result = write_result
      @raise_on_write = raise_on_write
      @writes = []
    end

    def write(path, colorize)
      @writes << [path, colorize]
      raise IOError, 'falha simulada' if @raise_on_write
      return false unless @write_result

      File.binwrite(path, @bytes)
      true
    end
  end

  class Material
    attr_reader :name, :display_name, :color, :alpha, :texture, :materialType

    Color = Struct.new(:red, :green, :blue)

    def initialize(name, rgb:, alpha: 1.0, texture: nil, material_type: nil, display_name: nil)
      @name = name
      @display_name = display_name || name
      @color = Color.new(*rgb)
      @alpha = alpha
      @texture = texture
      @materialType = material_type || (texture ? 1 : 0)
    end
  end

  class Selection
    def initialize(entities)
      @entities = entities
    end

    def empty?
      @entities.empty?
    end

    def to_a
      @entities.dup
    end
  end

  class Model
    attr_reader :entities, :selection, :title, :options, :path

    def initialize(entities, selection: [], units: 2, title: 'modelo de teste', path: '')
      @entities = entities
      @path = path
      @selection = Selection.new(selection)
      @title = title
      @options = { 'UnitsOptions' => { 'LengthUnit' => units } }
    end
  end
end

# Atalhos para montar modelos nos testes.
module Fakes
  IDENTITY = Geom::Transformation.new

  def self.face(points, **opts)
    Sketchup::Face.new(points, **opts)
  end

  def self.edge(**opts)
    Sketchup::Edge.new(**opts)
  end

  # Caixa de 6 faces (arestas alinhadas aos eixos), normais para fora.
  def self.box_faces(w, d, h, origin: [0, 0, 0], **opts)
    x0, y0, z0 = origin
    x1 = x0 + w
    y1 = y0 + d
    z1 = z0 + h
    [
      [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]], # baixo (-Z)
      [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], # cima (+Z)
      [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], # frente (-Y)
      [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]], # trás (+Y)
      [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], # esquerda (-X)
      [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]]  # direita (+X)
    ].map { |pts| face(pts, **opts) }
  end

  def self.definition(name, entities, **opts)
    Sketchup::ComponentDefinition.new(name, entities, **opts)
  end

  def self.instance(definition, transformation: IDENTITY, material: nil, name: '', **opts)
    Sketchup::ComponentInstance.new(definition, transformation: transformation,
                                                material: material, name: name, **opts)
  end

  # Grupo: cria a própria definição, como o SketchUp faz.
  def self.group(entities, transformation: IDENTITY, material: nil, name: '', **opts)
    definition = Sketchup::ComponentDefinition.new("Group##{entities.object_id % 1000}", entities)
    Sketchup::Group.new(definition, transformation: transformation, material: material, name: name, **opts)
  end

  def self.material(name, **opts)
    Sketchup::Material.new(name, **opts)
  end

  def self.texture(filename, width, height, **opts)
    Sketchup::Texture.new(filename, width, height, **opts)
  end

  def self.layer(name, visible: true, folder: nil)
    Sketchup::Layer.new(name, visible: visible, folder: folder)
  end

  def self.legacy_layer(name, visible: true)
    Sketchup::LegacyLayer.new(name, visible: visible)
  end

  def self.layer_folder(name, visible: true, folder: nil)
    Sketchup::LayerFolder.new(name, visible: visible, folder: folder)
  end

  # Bytes mínimos que começam com a assinatura de cada formato.
  def self.jpeg_bytes
    "\xFF\xD8\xFF\xE0\x00\x10JFIF\x00".b + ("\0".b * 16)
  end

  def self.bmp_bytes
    'BM'.b + (" ".b * 30)
  end

  def self.model(entities, **opts)
    Sketchup::Model.new(entities, **opts)
  end

  def self.translation(x, y, z)
    Geom::Transformation.translation(Geom::Vector3d.new(x, y, z))
  end

  def self.scaling(sx, sy, sz)
    Geom::Transformation.scaling(sx, sy, sz)
  end

  def self.rotation_z(degrees)
    Geom::Transformation.rotation_z(degrees)
  end

  # PNG válido (RGB, padrão xadrez) sem dependências além do zlib da stdlib.
  def self.png_bytes(width = 4, height = 4)
    require 'zlib'
    rows = Array.new(height) do |y|
      "\0".b + Array.new(width) { |x| ((x + y).even? ? [200, 140, 80] : [120, 80, 40]).pack('C3') }.join
    end
    chunk = lambda do |type, data|
      [data.bytesize].pack('N') + type + data + [Zlib.crc32(type + data)].pack('N')
    end
    "\x89PNG\r\n\x1a\n".b +
      chunk.call('IHDR', [width, height, 8, 2, 0, 0, 0].pack('NNCCCCC')) +
      chunk.call('IDAT', Zlib::Deflate.deflate(rows.join)) +
      chunk.call('IEND', ''.b)
  end
end
