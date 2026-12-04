# frozen_string_literal: true

$LOAD_PATH.unshift(File.expand_path('..', __dir__))
$LOAD_PATH.unshift(File.expand_path('fakes', __dir__))

require 'minitest/autorun'
require 'json'

require_relative 'matrix_helper'

# Leitura mínima de GLB para os testes.
module GlbHelper
  # Lê o cabeçalho e os chunks; devolve [json_hash, bin_string_ou_nil].
  def parse_glb(bytes)
    magic, version, length = bytes.byteslice(0, 12).unpack('a4VV')
    assert_equal 'glTF', magic
    assert_equal 2, version
    assert_equal bytes.bytesize, length

    chunks = []
    offset = 12
    while offset < bytes.bytesize
      clen, ctype = bytes.byteslice(offset, 8).unpack('Va4')
      assert_equal 0, clen % 4, 'chunk não alinhado em 4 bytes'
      chunks << [ctype, bytes.byteslice(offset + 8, clen)]
      offset += 8 + clen
    end
    assert_equal bytes.bytesize, offset
    assert_equal 'JSON', chunks[0][0]
    json = JSON.parse(chunks[0][1].dup.force_encoding('UTF-8'))
    bin = nil
    if chunks.size > 1
      assert_equal "BIN\0", chunks[1][0]
      bin = chunks[1][1]
    end
    assert_operator chunks.size, :<=, 2
    [json, bin]
  end
end

module Minitest
  class Test
    def assert_floats_in_delta(expected, actual, delta = 1e-9, msg = nil)
      assert_equal expected.size, actual.size, msg || 'tamanhos diferentes'
      expected.each_with_index do |value, i|
        assert_in_delta value, actual[i], delta, "#{msg} [#{i}]"
      end
    end
  end
end
