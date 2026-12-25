# frozen_string_literal: true

require 'spec_helper'

# Regressions where formatting dropped, duplicated or altered parts of the program.
RSpec.describe Rfmt, 'code preservation' do
  def expect_format(source, expected = source)
    expect(Rfmt.format(source)).to eq(expected)
    expect(Rfmt.format(expected)).to eq(expected)
  end

  describe 'branches after an empty branch' do
    it 'keeps else when the then branch is empty' do
      expect_format(<<~RUBY)
        if ready
        else
          wait
        end
      RUBY
    end

    it 'keeps elsif and else when the then branch only has a comment' do
      expect_format(<<~RUBY)
        if ready
          # nothing to do
        elsif late
          hurry
        else
          wait
        end
      RUBY
    end

    it 'keeps else of an unless without a body' do
      expect_format(<<~RUBY)
        unless ready
        else
          start
        end
      RUBY
    end

    it 'keeps else of an assigned conditional without a then body' do
      result = described_class.format("x = if ready\nelse\n  1\nend\n")

      expect(result).to match(/else\n\s+1\n/)
    end
  end

  describe 'block parameters' do
    it 'keeps parameters spread over several lines' do
      result = described_class.format("run do |first,\n        second|\n  first\nend\n")

      expect(result).to include('first,').and include('second|')
    end

    it 'does not take a pipe in the body for parameters' do
      expect_format(<<~RUBY)
        run do
          a | b | c
        end
      RUBY
    end

    it 'keeps a default value that contains a pipe' do
      expect_format(<<~RUBY)
        run do |a, b = (1 | 2)|
          a
        end
      RUBY
    end
  end

  describe 'literal contents' do
    it 'keeps trailing whitespace inside a multi-line string' do
      expect_format("text = \"first  \n  second\t\nthird\"\n")
    end

    it 'keeps trailing whitespace inside a heredoc' do
      expect_format("text = <<~TEXT\n  first  \n  second\t\nTEXT\n")
    end

    it 'still strips trailing whitespace from code' do
      expect_format("a = 1  \nb = 2\t\n", "a = 1\nb = 2\n")
    end

    it 'does not indent a multi-line string inside a realigned chain' do
      result = described_class.format("foo.bar(\"a\n  b\")\n  .baz\n")

      expect(result).to include("\"a\n  b\"")
    end
  end

  describe 'modifiers and headers' do
    it 'keeps a postfix condition after a multi-line shift' do
      result = described_class.format("list << build(\n  1\n) if ready\n")

      expect(result).to include(') if ready')
    end

    it 'does not duplicate a superclass written on the next line' do
      result = described_class.format("class Foo <\n    Struct.new(:a)\nend\n")

      expect(result.scan('Struct.new').size).to eq(1)
    end

    it 'keeps a body that starts on the class line' do
      expect(described_class.format("class Foo; bar\nend\n")).to include('bar')
    end

    it 'formats destructuring parameters' do
      expect_format("def f((a, b))\n  a\nend\n")
    end

    it 'keeps the operator of a singleton method definition' do
      expect_format("def self::foo\n  1\nend\n")
    end
  end

  describe 'comments' do
    it 'does not duplicate a comment on a rescue line' do
      expect_format(<<~RUBY)
        begin
          run
        rescue IOError # disk is full
          stop
        end
      RUBY
    end

    it 'keeps a trailing comment in the clause it belongs to' do
      expect_format(<<~RUBY)
        case kind
        when :a
          first
          # still about a
        when :b
          second
        end
      RUBY
    end

    it 'emits a comment inside a multi-line condition once' do
      result = described_class.format("if a && # why\n   b\n  run\nend\n")

      expect(result.scan('# why').size).to eq(1)
    end

    it 'keeps an embedded document inside its method' do
      expect_format("def f\n  a\n=begin\nnote\n=end\n  b\nend\n")
    end
  end
end
