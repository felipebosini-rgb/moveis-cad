# frozen_string_literal: true

# Álgebra mínima de matrizes 4x4 em ordem coluna-maior (como Transformation#to_a),
# usada só pelos testes.
module MatrixHelper
  IDENTITY = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0].freeze

  # a * b (aplica b primeiro, depois a).
  def self.multiply(a, b)
    out = Array.new(16, 0.0)
    4.times do |col|
      4.times do |row|
        out[col * 4 + row] = (0...4).inject(0.0) { |sum, k| sum + a[k * 4 + row] * b[col * 4 + k] }
      end
    end
    out
  end

  # Aplica a matriz a um ponto [x, y, z].
  def self.apply(m, p)
    x, y, z = p
    [m[0] * x + m[4] * y + m[8] * z + m[12],
     m[1] * x + m[5] * y + m[9] * z + m[13],
     m[2] * x + m[6] * y + m[10] * z + m[14]]
  end

  def self.translation(x, y, z)
    m = IDENTITY.dup
    m[12], m[13], m[14] = x, y, z
    m
  end

  def self.scaling(sx, sy, sz)
    m = IDENTITY.dup
    m[0], m[5], m[10] = sx, sy, sz
    m
  end

  def self.rotation_z(degrees)
    r = degrees * Math::PI / 180.0
    m = IDENTITY.dup
    m[0] = Math.cos(r)
    m[1] = Math.sin(r)
    m[4] = -Math.sin(r)
    m[5] = Math.cos(r)
    m
  end

  # Determinante da parte 3x3.
  def self.determinant3(m)
    m[0] * (m[5] * m[10] - m[9] * m[6]) -
      m[4] * (m[1] * m[10] - m[9] * m[2]) +
      m[8] * (m[1] * m[6] - m[5] * m[2])
  end
end
