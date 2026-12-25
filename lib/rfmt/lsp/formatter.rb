# frozen_string_literal: true

require 'rfmt'

module Rfmt
  module LSP
    class Formatter
      def self.format_edits(source)
        formatted = source.empty? ? "\n" : Rfmt.format(source)
        return [] if formatted == source

        [
          {
            range: full_document_range(source),
            newText: formatted
          }
        ]
      rescue Rfmt::Error
        []
      end

      def self.full_document_range(source)
        return { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } } if source.empty?

        lines = source.split("\n", -1)

        {
          start: { line: 0, character: 0 },
          end: {
            line: lines.length - 1,
            # LSP positions count UTF-16 code units, not characters
            character: lines.last.encode(Encoding::UTF_16LE).bytesize / 2
          }
        }
      end
    end
  end
end
