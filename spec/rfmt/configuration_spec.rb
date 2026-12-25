# frozen_string_literal: true

require 'spec_helper'
require 'tmpdir'
require 'rfmt/configuration'

RSpec.describe Rfmt::Configuration do
  around do |example|
    Dir.mktmpdir { |dir| Dir.chdir(dir) { example.run } }
  end

  def touch(*paths)
    paths.each do |path|
      FileUtils.mkdir_p(File.dirname(path))
      File.write(path, "x = 1\n")
    end
  end

  def config(yaml)
    File.write('.rfmt.yml', yaml)
    described_class.discover
  end

  it 'keeps the defaults for an empty file and for keys without a value' do
    expect(config('').config).to eq(described_class::DEFAULT_CONFIG)
    expect(config("include:\nexclude:\n").config).to eq(described_class::DEFAULT_CONFIG)
  end

  it 'reports a file that is not a mapping or not valid YAML' do
    ["- a\n", "a: [\n", "version: 2020-01-01\n"].each do |yaml|
      expect { config(yaml) }.to raise_error(described_class::ConfigError)
    end
  end

  it 'lists a file matched by several patterns once' do
    touch('a.rb')

    expect(config("include: ['**/*.rb', 'a.rb']").files_to_format).to eq(['./a.rb'])
  end

  it 'excludes by pattern, including braces' do
    touch('a.rb', 'vendor/x/b.rb', 'db/schema.rb', 'gen/c.rb')

    files = config("exclude: ['vendor/**/*', '{db,gen}/*.rb']").files_to_format

    expect(files).to eq(['./a.rb'])
  end

  describe '#files_in' do
    it 'applies the patterns relative to the current directory' do
      touch('app/a.rb', 'app/skip/b.rb', 'application/c.rb', 'd.rb')

      expect(config("exclude: ['app/skip/**/*']").files_in('app')).to eq(['./app/a.rb'])
    end

    it 'supports directories outside of the current one' do
      touch('one/a.rb', 'two/b.rb')

      Dir.chdir('two') { expect(described_class.new.files_in('../one')).to eq(['../one/a.rb']) }
    end
  end
end
