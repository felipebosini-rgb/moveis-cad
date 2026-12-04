# frozen_string_literal: true

require_relative 'test_helper'
require 'furniture_cad_exporter/constants'
require 'furniture_cad_exporter/scene'
require 'furniture_cad_exporter/coords'

class TestCoords < Minitest::Test
  Coords = FurnitureCad::SketchupExporter::Coords

  def test_point_converte_polegadas_e_eixos
    assert_floats_in_delta [0.0254, 0.0762, -0.0508], Coords.point(1, 2, 3)
  end

  def test_vector_troca_eixos_sem_escala
    assert_floats_in_delta [0, 1, 0], Coords.vector(0, 0, 1)
    assert_floats_in_delta [0, 0, -1], Coords.vector(0, 5, 0)
  end

  def test_vector_normaliza
    v = Coords.vector(3, 0, 4)
    assert_floats_in_delta [0.6, 0.8, 0.0], v
  end

  def test_matrix_identidade
    assert_floats_in_delta MatrixHelper::IDENTITY, Coords.matrix(MatrixHelper::IDENTITY)
  end

  def test_matrix_translacao
    m = Coords.matrix(MatrixHelper.translation(10, 20, 30))
    assert_floats_in_delta [0.254, 0.762, -0.508], m[12..14]
    # A parte linear continua identidade.
    assert_floats_in_delta [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0], m[0..11]
    assert_in_delta 1.0, m[15]
  end

  def test_matrix_consistente_com_point
    t = MatrixHelper.multiply(
      MatrixHelper.translation(5, -7, 12),
      MatrixHelper.multiply(MatrixHelper.rotation_z(90), MatrixHelper.scaling(-1, 1, 1))
    )
    [[1, 2, 3], [-4, 0.5, 9], [0, 0, 0]].each do |p|
      esperado = Coords.point(*MatrixHelper.apply(t, p))
      obtido = MatrixHelper.apply(Coords.matrix(t), Coords.point(*p))
      assert_floats_in_delta esperado, obtido, 1e-9
    end
  end

  def test_matrix_escala_nao_uniforme_preservada
    m = Coords.matrix(MatrixHelper.scaling(2, 3, 4))
    # X fica X, Z do SketchUp vira Y, Y do SketchUp vira -Z (escala segue o eixo).
    assert_floats_in_delta [2.0, 4.0, 3.0], [m[0], m[5], m[10]]
  end

  def test_matrix_espelhada_mantem_determinante_negativo
    m = Coords.matrix(MatrixHelper.scaling(-1, 1, 1))
    assert_operator MatrixHelper.determinant3(m), :<, 0
  end

  def test_srgb_to_linear
    assert_equal 1.0, Coords.srgb_to_linear(255)
    assert_equal 0.0, Coords.srgb_to_linear(0)
    assert_in_delta 0.2158, Coords.srgb_to_linear(128), 1e-3
  end

  # ---- w diferente de 1 ----

  def test_matrix_divide_tudo_por_w
    m = MatrixHelper::IDENTITY.dup
    m[15] = 0.5
    assert_floats_in_delta [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1], Coords.matrix(m)
  end

  def test_matrix_w_divide_tambem_a_translacao
    m = MatrixHelper.translation(10, 0, 0)
    m[15] = 2.0
    assert_in_delta 0.127, Coords.matrix(m)[12], 1e-12
  end

  def test_matrix_ignora_w_zero
    m = MatrixHelper::IDENTITY.dup
    m[15] = 0.0
    assert_floats_in_delta [1, 1, 1], [Coords.matrix(m)[0], Coords.matrix(m)[5], Coords.matrix(m)[10]]
  end

  # ---- decomposição TRS ----

  def test_trs_aceita_rotacao_escala_e_espelho
    [MatrixHelper::IDENTITY,
     MatrixHelper.scaling(2, 3, 4),
     MatrixHelper.scaling(-1, 1, 1),
     MatrixHelper.multiply(MatrixHelper.rotation_z(45), MatrixHelper.scaling(2, 1, 1)),
     MatrixHelper.multiply(MatrixHelper.translation(5, 6, 7), MatrixHelper.rotation_z(30))].each do |m|
      assert Coords.trs?(m), m.inspect
    end
  end

  def test_trs_rejeita_cisalhamento
    # Escala não uniforme aplicada DEPOIS da rotação cisalha o objeto.
    t = MatrixHelper.multiply(MatrixHelper.scaling(2, 1, 1), MatrixHelper.rotation_z(45))
    refute Coords.trs?(t)
  end

  def test_trs_tolera_ruido_numerico
    t = MatrixHelper.rotation_z(37)
    t[1] += 1e-10
    assert Coords.trs?(t)
  end

  def test_trs_considera_w
    t = MatrixHelper.multiply(MatrixHelper.scaling(2, 1, 1), MatrixHelper.rotation_z(45))
    t = t.map { |v| v * 4 }
    refute Coords.trs?(t)
  end

  # ---- álgebra em espaço glTF ----

  def test_multiply_e_transform_point
    a = MatrixHelper.translation(1, 2, 3)
    b = MatrixHelper.scaling(2, 2, 2)
    assert_floats_in_delta [3, 2, 3], Coords.transform_point(Coords.multiply(a, b), [1, 0, 0])
  end

  def test_transform_normal_usa_inversa_transposta
    # Escala (2,1,1): a normal de um plano inclinado 45 graus em XY deve virar (1/2, 1)/norma.
    n = Coords.transform_normal(MatrixHelper.scaling(2, 1, 1), [1, 1, 0])
    assert_floats_in_delta [0.5 / Math.sqrt(1.25), 1 / Math.sqrt(1.25), 0], n, 1e-12
  end

  def test_transform_normal_com_espelho_nao_inverte_a_direcao
    n = Coords.transform_normal(MatrixHelper.scaling(-1, 1, 1), [1, 0, 0])
    assert_floats_in_delta [-1, 0, 0], n
  end
end
