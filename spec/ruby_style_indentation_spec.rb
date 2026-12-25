# frozen_string_literal: true

require 'spec_helper'

RSpec.describe Rfmt, 'Ruby-style continuation indentation' do
  it 'aligns a chained call with the first call operator' do
    source = <<~RUBY
      module Api
        def create
          sanitized_basename = File.basename(file.original_filename, File.extname(file.original_filename))
            .gsub(/[^0-9A-Za-z_-]/, '_')
        end
      end
    RUBY

    expected = <<~RUBY
      module Api
        def create
          sanitized_basename = File.basename(file.original_filename, File.extname(file.original_filename))
                                   .gsub(/[^0-9A-Za-z_-]/, '_')
        end
      end
    RUBY

    expect(Rfmt.format(source)).to eq(expected)
  end

  it 'aligns an assigned conditional with its keyword' do
    source = <<~RUBY
      module Api
        def index
          @article_likes = if @article
            @article.article_likes
          else
            ArticleLike.all
          end
        end
      end
    RUBY

    expected = <<~RUBY
      module Api
        def index
          @article_likes = if @article
                             @article.article_likes
                           else
                             ArticleLike.all
                           end
        end
      end
    RUBY

    expect(Rfmt.format(source)).to eq(expected)
  end

  it 'aligns a chained call assigned to an instance variable' do
    source = <<~RUBY
      module Api
        def my_likes
          @article_likes = @current_user.article_likes.includes(:article)
            .order(created_at: :desc)
            .page(params[:page]).per(params[:per_page])
        end
      end
    RUBY

    expected = <<~RUBY
      module Api
        def my_likes
          @article_likes = @current_user.article_likes.includes(:article)
                                        .order(created_at: :desc)
                                        .page(params[:page]).per(params[:per_page])
        end
      end
    RUBY

    expect(Rfmt.format(source)).to eq(expected)
  end

  it 'is independent of the input continuation column and idempotent' do
    aligned = "value = service.fetch(:id)\n                       .decorate\n"
    flush = "value = service.fetch(:id)\n.decorate\n"
    expected = "value = service.fetch(:id)\n#{' ' * 15}.decorate\n"

    expect(Rfmt.format(aligned)).to eq(expected)
    expect(Rfmt.format(flush)).to eq(expected)
    expect(Rfmt.format(expected)).to eq(expected)
  end

  it 'uses the AST receiver rather than a dot inside an argument string' do
    source = "value = service.fetch(\"a.b\")\n .strip\n"
    expected = "value = service.fetch(\"a.b\")\n#{' ' * 15}.strip\n"

    expect(Rfmt.format(source)).to eq(expected)
  end

  it 'anchors a bare receiver continuation at the receiver end' do
    source = "result = build_value\n.foo\n"
    expected = "result = build_value\n#{' ' * 20}.foo\n"

    expect(Rfmt.format(source)).to eq(expected)
  end

  it 'aligns begin rescue clauses with an inline assignment opener' do
    source = <<~RUBY
      result = begin
        risky
      rescue
        fallback
      end
    RUBY
    expected = <<~RUBY
      result = begin
                 risky
               rescue
                 fallback
               end
    RUBY

    expect(Rfmt.format(source)).to eq(expected)
    expect(Rfmt.format(expected)).to eq(expected)
  end

  it 'aligns case clauses with an inline assignment opener' do
    source = <<~RUBY
      result = case kind
      when :a
        one
      else
        other
      end
    RUBY
    expected = <<~RUBY
      result = case kind
               when :a
                 one
               else
                 other
               end
    RUBY

    expect(Rfmt.format(source)).to eq(expected)
    expect(Rfmt.format(expected)).to eq(expected)
  end
end
