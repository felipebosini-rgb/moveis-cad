# frozen_string_literal: true

require_relative 'sketchup'

module Fakes
  MM = 1 / 25.4

  # Armário simples feito com dublês: duas laterais, base, tampo, uma porta com
  # textura e uma cópia espelhada do armário inteiro. As peças sem pintura
  # herdam o "Branco" do componente. Usado pelo teste de ponta a ponta e por
  # `rake validate`.
  #
  # Inclui um conjunto cisalhado (escala não uniforme depois de rotação, que o
  # glTF não aceita como matriz de nó) com um filho: a transformação vai
  # embutida nos vértices.
  #
  # Resultado esperado: 14 nós, 6 malhas, 72 triângulos, 2 materiais, 1 textura.
  def self.sample_cabinet_model
    branco = material('Branco', rgb: [240, 240, 235])
    textura = texture('madeira.png', 600 * MM, 700 * MM, bytes: png_bytes(8, 8))
    madeira = material('Madeira', rgb: [200, 140, 80], texture: textura)
    quad_uvs = [[0, 0], [1, 0], [1, 1], [0, 1]]

    largura = 600
    profundidade = 500
    altura = 800
    espessura = 18

    lateral = definition('Lateral', box_faces(espessura * MM, profundidade * MM, altura * MM))
    base = definition('Base', box_faces((largura - 2 * espessura) * MM, (profundidade - 20) * MM, espessura * MM))
    tampo = definition('Tampo', box_faces(largura * MM, profundidade * MM, espessura * MM))
    porta = definition('Porta', box_faces((largura - 2 * espessura) * MM, espessura * MM, 700 * MM,
                                          material: madeira, uvs: quad_uvs))

    pecas = [
      instance(lateral, name: 'Lateral esquerda'),
      instance(lateral, name: 'Lateral direita', transformation: translation((largura - espessura) * MM, 0, 0)),
      instance(base, name: 'Base', transformation: translation(espessura * MM, 20 * MM, 100 * MM)),
      instance(tampo, name: 'Tampo', transformation: translation(0, 0, (altura - espessura) * MM)),
      instance(porta, name: 'Porta', transformation: translation(espessura * MM, -espessura * MM, 90 * MM))
    ]
    armario = definition('Armário', pecas)

    original = instance(armario, name: 'Armário', material: branco)
    espelhado = instance(armario, name: 'Armário espelhado', material: branco,
                                  transformation: translation(-100 * MM, 0, 0) * scaling(-1, 1, 1))
    gaveta = instance(lateral, name: 'Peça filha', transformation: translation(0, 0, 400 * MM))
    conjunto = definition('Conjunto', box_faces(200 * MM, 200 * MM, 200 * MM) + [gaveta])
    cisalhado = instance(conjunto, name: 'Conjunto cisalhado',
                                   transformation: translation(800 * MM, 0, 0) * scaling(2, 1, 1) *
                                                   Geom::Transformation.rotation_z(45))

    model([original, espelhado, cisalhado], title: 'Armário de exemplo')
  end
end
