# frozen_string_literal: true

require 'spec_helper'
require 'tmpdir'
require 'rfmt/cache'

RSpec.describe Rfmt::Cache do
  around do |example|
    Dir.mktmpdir do |dir|
      @dir = dir
      example.run
    end
  end

  let(:cache_dir) { File.join(@dir, 'cache') }
  let(:file) { File.join(@dir, 'a.rb') }

  def cache(fingerprint: 'v1')
    described_class.new(cache_dir: cache_dir, fingerprint: fingerprint)
  end

  def mark(path)
    cache.tap { |c| c.mark_formatted(path) }.save
  end

  before { File.write(file, "x = 1\n") }

  it 'skips an unchanged file' do
    mark(file)

    expect(cache.needs_formatting?(file)).to be(false)
  end

  it 'notices an edit within the same second' do
    File.utime(Time.at(1000, 1), Time.at(1000, 1), file)
    mark(file)
    File.utime(Time.at(1000, 2), Time.at(1000, 2), file)

    expect(cache.needs_formatting?(file)).to be(true)
  end

  it 'notices a different size under the same mtime' do
    time = Time.at(1000)
    File.utime(time, time, file)
    mark(file)
    File.write(file, "x = 10\n")
    File.utime(time, time, file)

    expect(cache.needs_formatting?(file)).to be(true)
  end

  it 'is invalidated by a different fingerprint' do
    mark(file)

    expect(cache(fingerprint: 'v2').needs_formatting?(file)).to be(true)
  end

  it 'keeps equal relative paths of different directories apart' do
    time = Time.at(1000)
    %w[one two].each do |name|
      path = File.join(@dir, name, 'a.rb')
      FileUtils.mkdir_p(File.dirname(path))
      File.write(path, "x = 1\n")
      File.utime(time, time, path)
    end

    Dir.chdir(File.join(@dir, 'one')) { mark('a.rb') }

    Dir.chdir(File.join(@dir, 'one')) { expect(cache.needs_formatting?('a.rb')).to be(false) }
    Dir.chdir(File.join(@dir, 'two')) { expect(cache.needs_formatting?('a.rb')).to be(true) }
  end

  it 'starts empty when the cache file has an unexpected shape' do
    FileUtils.mkdir_p(cache_dir)
    File.write(File.join(cache_dir, 'cache.json'), '[]')

    expect(cache.needs_formatting?(file)).to be(true)
    expect { mark(file) }.not_to raise_error
  end
end
