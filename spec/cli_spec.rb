# frozen_string_literal: true

require 'spec_helper'
require 'rfmt/cli'

RSpec.describe Rfmt::CLI do
  let(:cli) { described_class.new }

  before do
    allow($stdout).to receive(:write)
    allow($stderr).to receive(:write)
  end

  describe '#version' do
    it 'displays version information' do
      expect { cli.version }.not_to raise_error
    end
  end

  describe '#format' do
    it 'formats a Ruby file' do
      require 'tempfile'

      Tempfile.create(['test', '.rb']) do |file|
        file.write("class Foo\ndef bar\n42\nend\nend")
        file.close

        expect { cli.format([file.path]) }.not_to raise_error
      end
    end
  end

  describe '--config' do
    require 'tmpdir'

    it 'applies formatter settings from the explicit config file' do
      Dir.mktmpdir do |dir|
        config_path = File.join(dir, 'custom.yml')
        File.write(config_path, "formatting:\n  indent_width: 4\n")
        file = File.join(dir, 'test.rb')
        File.write(file, "class Foo\ndef bar\n42\nend\nend\n")

        described_class.start(['format', '--config', config_path, '--no-cache', file])

        expect(File.read(file).lines).to include("    def bar\n")
      end
    end

    it 'fails fast when the config file does not exist' do
      expect do
        described_class.start(['format', '--config', 'missing.yml', 'x.rb'])
      end.to raise_error(SystemExit)
    end

    it 'fails fast when the config file is invalid' do
      Dir.mktmpdir do |dir|
        config_path = File.join(dir, 'broken.yml')
        File.write(config_path, "formatting:\n  line_length: 20\n")
        file = File.join(dir, 'test.rb')
        File.write(file, "x = 1\n")

        expect do
          described_class.start(['format', '--config', config_path, '--no-cache', file])
        end.to raise_error(SystemExit)
      end
    end
  end

  describe 'command line' do
    require 'open3'
    require 'rbconfig'

    # A separate process: exit status, muted output and locale are what users see
    def rfmt(*args, env: {})
      command = [RbConfig.ruby, '-I', File.expand_path('../lib', __dir__), File.expand_path('../exe/rfmt', __dir__)]
      output, status = Open3.capture2e(env, *command, '--cache-dir', File.join(@dir, 'cache'), *args, chdir: @dir)
      [output.force_encoding(Encoding::UTF_8), status.exitstatus]
    end

    def check(*args, **options)
      rfmt('--check', *args, **options)
    end

    def write(name, content)
      path = File.join(@dir, name)
      FileUtils.mkdir_p(File.dirname(path))
      File.write(path, content)
    end

    around do |example|
      Dir.mktmpdir do |dir|
        @dir = dir
        example.run
      end
    end

    it 'formats and checks directories' do
      write('app/a.rb', "if a\nb\nend\n")
      write('b.rb', "if a\nb\nend\n")

      expect(rfmt('app').last).to eq(0)
      expect(File.read(File.join(@dir, 'app/a.rb'))).to eq("if a\n  b\nend\n")

      output, status = check('.')
      expect(output).to include('./b.rb needs formatting').and include('1 file(s)')
      expect(status).to eq(1)
    end

    it 'checks again after the configuration changed' do
      write('a.rb', "if a\n  b\nend\n")
      expect(check('a.rb').last).to eq(0)

      write('.rfmt.yml', "formatting:\n  indent_width: 4\n")
      expect(check('a.rb').last).to eq(1)
    end

    it 'still reports errors and failures in quiet mode' do
      expect(check('--quiet', 'missing.rb')).to match([/No such file/, 1])

      write('a.rb', "if a\nb\nend\n")
      expect(check('--quiet', 'a.rb')).to match([/a\.rb needs formatting/, 1])
    end

    it 'reports a broken configuration file' do
      write('.rfmt.yml', "a: [\n")
      write('a.rb', "x = 1\n")

      expect(rfmt('a.rb')).to match([/Invalid YAML/, 1])
    end

    it 'reads files as UTF-8 whatever the locale' do
      write('a.rb', "x = 'あ'\n")

      expect(check('a.rb', env: { 'LC_ALL' => 'C' }).last).to eq(0)
    end
  end

  describe '#check' do
    it 'honors the options it shares with format' do
      Dir.mktmpdir do |dir|
        config_path = File.join(dir, 'four.yml')
        File.write(config_path, "formatting:\n  indent_width: 4\n")
        file = File.join(dir, 'a.rb')
        File.write(file, "if a\n    b\nend\n")
        args = [file, '--cache-dir', File.join(dir, 'cache')]

        expect { described_class.start(['check', *args, '--config', config_path]) }.not_to raise_error
        expect(File).to exist(File.join(dir, 'cache', 'cache.json'))
        expect { described_class.start(['check', *args]) }.to raise_error(SystemExit)
        expect(File.read(file)).to eq("if a\n    b\nend\n")
      end
    end
  end

  describe '#config_cmd' do
    it 'shows the effective formatter configuration' do
      Dir.mktmpdir do |dir|
        config_path = File.join(dir, 'custom.yml')
        File.write(config_path, "formatting:\n  indent_width: 7\n")

        output = StringIO.new
        allow($stdout).to receive(:write) { |s| output.write(s) }
        described_class.start(['config_cmd', '--config', config_path])

        expect(output.string).to include('indent_width: 7')
        expect(output.string).to include('line_length: 100')
      end
    end
  end
end
