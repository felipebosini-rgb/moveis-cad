# frozen_string_literal: true

require_relative 'constants'

module FurnitureCad
  module SketchupExporter
    # Conversão de coordenadas SketchUp -> glTF (Ruby puro).
    #
    # SketchUp: polegadas, Z para cima. glTF: metros, Y para cima.
    # Ponto (x, y, z) vira (x*S, z*S, -y*S) com S = 0.0254. A mudança de eixos
    # é uma rotação própria (determinante +1), então a orientação dos
    # triângulos é preservada.
    module Coords
      S = INCH_TO_M

      # Para cada eixo glTF i: vem do eixo SketchUp PERM[i], com sinal SIGN[i].
      PERM = [0, 2, 1].freeze
      SIGN = [1.0, 1.0, -1.0].freeze

      # Ponto em polegadas SketchUp -> [x, y, z] em metros glTF.
      def self.point(x, y, z)
        [x * S, z * S, -y * S]
      end

      # Direção SketchUp -> direção glTF, sem escala, normalizada.
      def self.vector(x, y, z)
        gx = x.to_f
        gy = z.to_f
        gz = -y.to_f
        len = Math.sqrt(gx * gx + gy * gy + gz * gz)
        # Vetor nulo não tem direção; devolve "para cima" em vez de NaN.
        return [0.0, 1.0, 0.0] if len.zero?

        [gx / len, gy / len, gz / len]
      end

      # Tolerância relativa para considerar duas colunas da matriz ortogonais.
      TRS_TOLERANCE = 1e-6

      # Se o elemento w (índice 15) não é 0 nem 1, divide a matriz toda por ele.
      def self.normalize_w(su)
        w = su[15]
        return su if w.nil? || w.zero? || w == 1

        su.map { |v| v / w.to_f }
      end

      # true se a parte 3x3 da matriz (SketchUp ou glTF; tanto faz, a mudança de
      # eixos preserva a ortogonalidade) pode ser decomposta em translação,
      # rotação e escala: colunas mutuamente ortogonais. Um cisalhamento (por
      # exemplo, escala não uniforme depois de uma rotação) não pode, e o glTF
      # não aceita isso como `matrix` de um nó.
      def self.trs?(m)
        m = normalize_w(m)
        cols = [m[0, 3], m[4, 3], m[8, 3]]
        lens = cols.map { |c| Math.sqrt(c.inject(0.0) { |sum, v| sum + v * v }) }
        [[0, 1], [0, 2], [1, 2]].all? do |i, j|
          next true if lens[i].zero? || lens[j].zero?

          dot = cols[i].zip(cols[j]).inject(0.0) { |sum, (a, b)| sum + a * b }
          dot.abs <= TRS_TOLERANCE * lens[i] * lens[j]
        end
      end

      # Transformation#to_a (16 valores, coluna-maior, polegadas) -> 16 floats
      # glTF (coluna-maior, metros). Calcula C * T * C^-1, onde C é a mudança de
      # eixos com escala S. A escala se cancela na parte linear e só multiplica
      # a translação. Nada é normalizado além do w: espelhamento e escala não
      # uniforme passam intactos.
      def self.matrix(su)
        su = normalize_w(su)
        out = Array.new(16, 0.0)
        3.times do |col|
          3.times do |row|
            out[col * 4 + row] = SIGN[row] * SIGN[col] * su[PERM[col] * 4 + PERM[row]]
          end
        end
        3.times { |row| out[12 + row] = S * SIGN[row] * su[12 + PERM[row]] }
        out[15] = 1.0
        out
      end

      # a * b para matrizes glTF 4x4 em ordem coluna-maior (aplica b primeiro).
      def self.multiply(a, b)
        out = Array.new(16, 0.0)
        4.times do |col|
          4.times do |row|
            out[col * 4 + row] = (0...4).inject(0.0) { |sum, k| sum + a[k * 4 + row] * b[col * 4 + k] }
          end
        end
        out
      end

      # Aplica uma matriz glTF a um ponto [x, y, z].
      def self.transform_point(m, p)
        x, y, z = p
        [m[0] * x + m[4] * y + m[8] * z + m[12],
         m[1] * x + m[5] * y + m[9] * z + m[13],
         m[2] * x + m[6] * y + m[10] * z + m[14]]
      end

      # Normal transformada pela inversa transposta da parte 3x3 (a matriz de
      # cofatores dividida pelo determinante), renormalizada. Com determinante
      # negativo (espelho) a direção continua apontando para fora.
      def self.transform_normal(m, n)
        a = ->(row, col) { m[col * 4 + row] }
        det = a.call(0, 0) * (a.call(1, 1) * a.call(2, 2) - a.call(1, 2) * a.call(2, 1)) -
              a.call(0, 1) * (a.call(1, 0) * a.call(2, 2) - a.call(1, 2) * a.call(2, 0)) +
              a.call(0, 2) * (a.call(1, 0) * a.call(2, 1) - a.call(1, 1) * a.call(2, 0))
        sign = det.negative? ? -1.0 : 1.0
        out = (0...3).map do |i|
          i1 = (i + 1) % 3
          i2 = (i + 2) % 3
          (0...3).inject(0.0) do |sum, j|
            j1 = (j + 1) % 3
            j2 = (j + 2) % 3
            cofactor = a.call(i1, j1) * a.call(i2, j2) - a.call(i1, j2) * a.call(i2, j1)
            sum + cofactor * sign * n[j]
          end
        end
        len = Math.sqrt(out.inject(0.0) { |sum, v| sum + v * v })
        return n if len.zero?

        out.map { |v| v / len }
      end

      # Determinante da parte 3x3 de uma matriz glTF.
      def self.determinant3(m)
        m[0] * (m[5] * m[10] - m[9] * m[6]) -
          m[4] * (m[1] * m[10] - m[9] * m[2]) +
          m[8] * (m[1] * m[6] - m[5] * m[2])
      end

      # Canal sRGB 0..255 -> linear 0.0..1.0.
      def self.srgb_to_linear(c255)
        c = c255 / 255.0
        return c / 12.92 if c <= 0.04045

        ((c + 0.055) / 1.055)**2.4
      end
    end
  end
end
