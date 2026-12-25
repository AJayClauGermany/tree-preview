# frozen_string_literal: true

require "json"
require_relative "other"

LIMIT = 3

module Acme
  # Runs jobs.
  class Runner < Base
    include Comparable
    attr_reader :name, :size
    attr_accessor :state

    DEFAULT = "x"

    def initialize(name, size: 1, *rest, &block)
      @name = name
    end

    def self.build(options = {})
      new(options)
    end

    class << self
      def shared; end
    end

    def ready? = true

    private

    def hidden
      yield
    end

    alias_method :other, :hidden
  end

  Point = Struct.new(:x, :y) do
    def dist
      0
    end
  end
end

def helper(a)
  a
end
