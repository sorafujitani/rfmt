# frozen_string_literal: true

require 'yaml'

module Rfmt
  # File selection and cache concerns only: formatter settings (indent_width
  # etc.) live in the Rust Config, reached via Rfmt.format(config_path:).
  class Configuration
    class ConfigError < StandardError; end

    DEFAULT_CONFIG = {
      'version' => '1.0',
      'include' => ['**/*.rb'],
      'exclude' => ['vendor/**/*', 'tmp/**/*', 'node_modules/**/*']
    }.freeze

    CONFIG_FILES = ['rfmt.yml', 'rfmt.yaml', '.rfmt.yml', '.rfmt.yaml'].freeze

    attr_reader :config

    def initialize(options = {})
      @config = load_configuration(options)
    end

    # Discover configuration file in current directory
    def self.discover
      config_file = CONFIG_FILES.find { |file| File.exist?(file) }
      config_file ? new(file: config_file) : new
    end

    # Get list of files to format based on include/exclude patterns
    def files_to_format(base_path: '.')
      # Exclude patterns are matched against the paths rather than globbed:
      # listing all of node_modules just to subtract it is slow.
      Array(@config['include'])
        .flat_map { |pattern| Dir.glob(pattern, base: base_path) }
        .uniq
        .reject { |path| excluded?(path) }
        .map { |path| File.join(base_path, path) }
        .select { |path| File.file?(path) }
    end

    # Get list of files to format below a directory. The patterns stay relative
    # to the current directory, unless the directory lies outside of it.
    def files_in(directory)
      root = File.expand_path(directory)
      return files_to_format(base_path: directory) unless root.start_with?(File.join(Dir.pwd, ''))

      files_to_format.select { |path| File.expand_path(path).start_with?(File.join(root, '')) }
    end

    private

    def excluded?(path)
      Array(@config['exclude']).any? do |pattern|
        File.fnmatch?(pattern, path, File::FNM_PATHNAME | File::FNM_EXTGLOB)
      end
    end

    # Keys without a value (`include:`) and an empty file keep the defaults
    def load_file(file)
      content = YAML.load_file(file) || {}
      raise ConfigError, "Configuration file is not a mapping: #{file}" unless content.is_a?(Hash)

      content.compact
    rescue Psych::Exception => e
      raise ConfigError, "Invalid YAML in configuration file: #{e.message}"
    end

    def load_configuration(options)
      config = deep_dup(DEFAULT_CONFIG)

      # Load from file if specified
      if (file = options[:file] || options['file'])
        config = deep_merge(config, load_file(file))
      end

      # Override with options
      options.delete(:file)
      options.delete('file')
      config = deep_merge(config, options) unless options.empty?

      config
    end

    def deep_merge(hash1, hash2)
      hash1.merge(hash2) do |_key, old_val, new_val|
        if old_val.is_a?(Hash) && new_val.is_a?(Hash)
          deep_merge(old_val, new_val)
        else
          new_val
        end
      end
    end

    def deep_dup(hash)
      hash.transform_values do |value|
        value.is_a?(Hash) ? deep_dup(value) : value.dup
      end
    end
  end
end
