# frozen_string_literal: true

# Dublê de `require 'extensions.rb'` do SketchUp.
class SketchupExtension
  attr_reader :name, :path
  attr_accessor :version, :description, :creator, :copyright

  def initialize(name, path)
    @name = name
    @path = path
  end
end
