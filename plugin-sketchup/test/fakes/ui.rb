# frozen_string_literal: true

# Dublês mínimos de UI e de file_loaded?/file_loaded, só para carregar
# main.rb e o carregador sob teste.

MB_OK = 0
MB_YESNO = 4
IDOK = 1
IDYES = 6
IDNO = 7
TB_HIDDEN = 0
TB_VISIBLE = 1
TB_NEVER_SHOWN = -1

module UI
  class Command
    attr_reader :text, :block
    attr_accessor :small_icon, :large_icon, :tooltip, :status_bar_text, :menu_text

    def initialize(text, &block)
      @text = text
      @block = block
    end

    def invoke
      @block.call
    end
  end

  class Menu
    attr_reader :items

    def initialize
      @items = []
    end

    def add_item(command)
      @items << command
    end
  end

  class Toolbar
    attr_reader :name, :items, :shown, :restored
    attr_accessor :last_state

    # Última barra criada, para os testes inspecionarem.
    class << self
      attr_accessor :last_created, :next_last_state
    end

    def initialize(name)
      @name = name
      @items = []
      @shown = false
      @restored = false
      @last_state = Toolbar.next_last_state.nil? ? TB_NEVER_SHOWN : Toolbar.next_last_state
      Toolbar.last_created = self
    end

    def get_last_state
      @last_state
    end

    def restore
      @restored = true
    end

    def add_item(command)
      @items << command
      self
    end

    def show
      @shown = true
    end
  end

  class << self
    attr_accessor :savepanel_result, :yesno_answer
    attr_reader :messages, :message_types, :savepanel_calls

    def reset!
      @menus = {}
      @messages = []
      @message_types = []
      @savepanel_calls = []
      @savepanel_result = nil
      @yesno_answer = IDYES
      Toolbar.last_created = nil
      Toolbar.next_last_state = nil
    end

    def menu(name)
      @menus ||= {}
      @menus[name] ||= Menu.new
    end

    def menus
      @menus ||= {}
    end

    def savepanel(title, directory, filename)
      @savepanel_calls << [title, directory, filename]
      @savepanel_result
    end

    def messagebox(message, type = MB_OK)
      @messages << message
      @message_types << type
      type == MB_YESNO ? @yesno_answer : IDOK
    end
  end
end
UI.reset!

module Sketchup
  class << self
    attr_accessor :status_text
  end
end

$file_loaded_registry ||= {}

def file_loaded?(path)
  $file_loaded_registry[path] ? true : false
end

def file_loaded(path)
  $file_loaded_registry[path] = true
end
