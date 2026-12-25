# frozen_string_literal: true

require 'json'
require 'fileutils'

module Rfmt
  # Cache system for formatted files
  # A file is skipped while its mtime, its size and the fingerprint of the
  # formatter that produced it are all unchanged.
  class Cache
    class CacheError < StandardError; end

    DEFAULT_CACHE_DIR = File.expand_path('~/.cache/rfmt').freeze

    attr_reader :cache_dir

    # @param fingerprint [String, nil] Identifies everything besides the file
    #   that affects its formatted output (rfmt version, configuration)
    def initialize(cache_dir: DEFAULT_CACHE_DIR, fingerprint: nil)
      @cache_dir = cache_dir
      @fingerprint = fingerprint
      @cache_data = {}
      ensure_cache_dir
      load_cache
    end

    # Check if file needs formatting
    # Returns true if the file or the formatter changed, or it is not in cache
    def needs_formatting?(file_path)
      return true unless File.exist?(file_path)

      @cache_data[cache_key(file_path)] != entry_for(file_path)
    end

    # Mark file as formatted in its current state
    def mark_formatted(file_path)
      return unless File.exist?(file_path)

      @cache_data[cache_key(file_path)] = entry_for(file_path)
    end

    # Save cache to disk
    def save
      # Written aside and renamed so that a concurrent run never reads half a file
      tmp_path = "#{cache_file}.#{Process.pid}.tmp"
      File.write(tmp_path, JSON.generate(@cache_data))
      File.rename(tmp_path, cache_file)
    ensure
      FileUtils.rm_f(tmp_path) if tmp_path
    end

    # Clear all cache data
    def clear
      @cache_data = {}
      save
    end

    # Remove cache for specific file
    def invalidate(file_path)
      @cache_data.delete(cache_key(file_path))
    end

    # Get cache statistics
    def stats
      {
        total_files: @cache_data.size,
        cache_dir: @cache_dir,
        cache_size_bytes: cache_size
      }
    end

    # Prune old cache entries (files that no longer exist)
    def prune
      before_count = @cache_data.size
      @cache_data.delete_if { |file_path, _| !File.exist?(file_path) }
      after_count = @cache_data.size
      pruned = before_count - after_count

      save if pruned.positive?
      pruned
    end

    private

    def cache_file
      File.join(@cache_dir, 'cache.json')
    end

    # The cache is shared by all projects, so relative paths would collide
    def cache_key(file_path)
      File.expand_path(file_path)
    end

    # Full-resolution mtime: an edit within the same second must be noticed
    def entry_for(file_path)
      stat = File.stat(file_path)
      {
        'mtime' => stat.mtime.strftime('%s.%N'),
        'size' => stat.size,
        'fingerprint' => @fingerprint
      }
    end

    def ensure_cache_dir
      FileUtils.mkdir_p(@cache_dir)
    rescue StandardError => e
      raise CacheError, "Failed to create cache directory: #{e.message}"
    end

    def load_cache
      return unless File.exist?(cache_file)

      content = JSON.parse(File.read(cache_file, encoding: Encoding::UTF_8))
      @cache_data = content if content.is_a?(Hash)
    rescue JSON::ParserError => e
      warn "Warning: Failed to parse cache file, starting with empty cache: #{e.message}"
      @cache_data = {}
    rescue StandardError => e
      warn "Warning: Failed to load cache, starting with empty cache: #{e.message}"
      @cache_data = {}
    end

    def cache_size
      return 0 unless File.exist?(cache_file)

      File.size(cache_file)
    end
  end
end
