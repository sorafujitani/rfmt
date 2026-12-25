## [Unreleased]

### Changed

- Multi-line method chains now align continuation operators with the first call operator, and inline block assignments align their clauses with the right-hand-side opener
- Comments no longer slow formatting down quadratically: a generated file with 8,000 comments went from 753 ms to 17 ms
- The cache recognizes a file by its absolute path, full-resolution mtime, size, rfmt version and effective configuration; existing entries are re-checked once
- `exclude` patterns are matched against the included files instead of being globbed, so large excluded trees are no longer listed a second time

### Fixed

Code that formatting used to drop or change:

- `elsif`/`else` branches following an empty or comment-only `if`/`unless` branch were dropped
- Block parameters on several lines, on the next line or with a `|` in a default value were lost or misread
- A postfix `if`/`unless` after a multi-line `<<` statement was dropped
- Trailing whitespace inside strings, heredocs and other literals was stripped, and re-indenting a chain changed the contents of multi-line strings
- `class Foo <` with the superclass on the next line duplicated the superclass; `class Foo; bar` dropped the body
- `def self::foo` was rewritten to `def self.foo`
- Destructuring parameters, multi-line endless methods, multi-line `rescue` lists with comments, and a heredoc argument combined with a `do` block failed to format

Comments:

- Comments on `rescue` lines and inside multi-line conditions, superclasses and `case` subjects were duplicated
- Comments at the end of a clause moved to another clause or to the end of the file, and `=begin`/`=end` blocks moved out of their method

Command line and editors:

- `rfmt .`, `rfmt check .` and `rfmt app/` work as documented; directories used to fail with "Is a directory"
- `rfmt check` honors `--config`, `--diff`, `--quiet`, `--cache-dir`, `--no-cache`, `--parallel` and `--jobs` instead of silently ignoring them
- `--quiet` reports errors, unformatted files and the summary instead of printing nothing
- Unexpected errors print a message instead of exiting silently with status 1
- The cache no longer hides edits made within the same second or skips files after a configuration change or rfmt upgrade
- An empty configuration file, or a key without a value, falls back to the defaults, and an invalid file is reported clearly
- Files matched by several `include` patterns are processed once
- Non-ASCII files are read as UTF-8 regardless of the locale
- LSP: edits cover the whole document when its last line has characters outside the BMP, and non-ASCII file URIs are decoded as UTF-8

Build:

- Require rb_sys 0.9.130 or later: earlier versions build an extension that macOS 27 refuses to load
- The release build no longer strips the extension, because macOS 27 refuses to load the library that rustc strips

## [2.0.0.beta1] - 2026-07-22

Parsing now happens natively in Rust. The Ruby-side Prism parse and JSON handoff have been replaced by the ruby-prism crate with prism statically linked into the extension; Ruby remains the CLI/LSP shell.

### Changed

- Native parsing via the ruby-prism crate: in-process formatting is about 22x faster: 0.19 ms/file measured with `scripts/bench_format.rb`, against a historical pre-migration baseline of 4.28 ms/file
- `--config` is now honored when formatting
- File writes are atomic (write to a temp file, then rename)

### Added

- Output-validation guard: formatted output is re-parsed and rejected if it fails to parse
- Corpus check (`scripts/corpus_check.rb`): reformats every Ruby file in the repository and verifies AST equivalence with the prism gem; runs in CI alongside the parity fixtures

### Fixed

- The `__END__` data section is no longer dropped from formatted output; everything from `__END__` to EOF is preserved byte-for-byte
- Method chain continuation indentation is now computed from the statement's output position instead of its input column, so misindented input converges in a single pass; heredoc bodies inside a reformatted chain keep their content byte-identical
- A trailing comment on an `else` line stays on that line instead of moving below it

### Removed

- prism gem runtime dependency; it remains a development-only dependency for the corpus check and parity fixtures

## [1.7.0] - 2026-06-04

rfmt now ships a standalone LSP server. Point any LSP-capable editor at `rfmt-lsp` and you get format-on-save — no Ruby LSP, no Gemfile, and no editor-specific plugin required. This makes rfmt usable from Helix, Neovim, Emacs, and any other LSP client, including in projects that don't bundle rfmt.

### Added

- Standalone LSP server `rfmt-lsp` (#108). Provides format-on-save in any LSP-capable editor without requiring Ruby LSP or a Gemfile:
  - `textDocument/formatting` with full document sync; unsaved buffer contents are formatted via `didOpen`/`didChange` tracking
  - `.rfmt.yml` is resolved relative to the workspace root (`rootUri`/`workspaceFolders`)
  - Graceful handling of syntax errors (returns no edits instead of crashing), empty files, and unsupported LSP methods
  - New `exe/rfmt-lsp` executable shipped with the gem
- Editor setup guides for the standalone server (Neovim, Helix, Emacs eglot) in `docs/editors.md`

## [1.6.3] - 2026-04-24

Minor stability refinements on top of the 1.6.x architecture release. See the 1.6.1 notes below for the feature set this series delivers.

## [1.6.2] - 2026-04-24

Minor stability refinements on top of the 1.6.x architecture release. See the 1.6.1 notes below for the feature set this series delivers.

## [1.6.1] - 2026-04-24

Follow-up release consolidating the 1.6.0 architecture work.

### Rule-based formatter

The rule-based `format/` pipeline (`Formatter`, `Registry`, `Rule`) is the canonical formatting path, replacing the legacy monolithic emitter. Rules covering body indentation (`StatementsRule`), singleton classes (`SingletonClassRule`), and variable writes (`VariableWriteRule`) ship as part of the default registry. The Intermediate Representation (IR) module decouples parsing from emission for composability and testability.

### Method chain reformatting

Multi-line method chains can be reformatted from aligned style (indented under the first dot) to indented style (one level beyond the receiver), preserving the source's base indent. The pass is wired into the fallback path for resilience.

### Printer optimizations

The printer carries a pre-computed indent cache and inline hints for the hot path; `reformat_chain_lines` has been deduplicated across rules and uses `Cow<str>` to avoid allocations on pass-through.

### Editor integration

Setup guides for VSCode, Neovim, Helix, Emacs, and Zed land in the repository; every editor uses the Ruby LSP addon system, so there are no editor-specific plugins to maintain. The README's Editor Integration section replaces the previous "Coming Soon" placeholder with a VSCode quick start.

## [1.6.0] - 2026-04-23

### Added
- **Rule-based formatter architecture**: new modular `format/` pipeline (`Formatter`, `Registry`, `Rule`) replacing the legacy monolithic emitter
- **Intermediate Representation (IR) module**: decouples parsing from emission for composability and testability
- New formatter rules: `StatementsRule` (body indentation), `SingletonClassRule`, `VariableWriteRule`
- Method chain reformatting: convert aligned style to indented style when lines exceed the configured width
- Chain reformatting wired into the fallback path for resilience
- `config` module exported for test consumption
- **Editor Integration Documentation**: comprehensive setup guides for VSCode, Neovim, Helix, Emacs, and Zed
  - VSCode: Format on Save configuration with Ruby LSP, settings reference table, project-specific setup
  - Zed: full configuration with `initialization_options` and `format_on_save`
  - All editors work through the Ruby LSP addon system — no editor-specific plugins required
- README: Editor Integration section updated with VSCode quick start (replacing "Coming Soon")

### Changed
- Printer optimized with indent cache and inline hints
- `reformat_chain_lines` deduplicated across rules and optimized with `Cow` to reduce allocations
- README: Neovim integration updated from CLI-based to Ruby LSP-based approach
- Removed Sublime Text section from editor documentation (replaced by Zed)

### Fixed
- Prism comment JSON deserialization now accepts `comment_type` and `embdoc` fields (#97)
- BTreeMap range panic when computing comment indices on edge inputs
- Comment duplication during source extraction
- Empty source input handled gracefully by the formatter runner
- Clippy warnings: use `repeat_n`

### Removed
- Legacy `Emitter` module (1844 LOC) — superseded by the new `Formatter`

## [1.5.3] - 2026-02-22

### Changed
- Update package dependencies

## [1.5.2] - 2026-02-21

### Added
- Instance variable write node emission support (#92)

### Changed
- Nix dev environment optimization (build caching, direnv support, devShell splitting)
- Code formatting improvements (clippy, rustfmt)

### Fixed
- Fix Nix bundler version conflict (remove pkgs.bundler, use Ruby built-in)

## [1.5.1] - 2026-02-21

### Fixed
- Fix inline modifier `if`/`unless` formatting (#87)
- Fix heredoc command incorrectly removed (#90, #86)
- Fix method chain command dependency handling (#89, #85)

### Added
- Heredoc comment deletion support
- Place block loop emission support

### Changed
- Update README.md
- Code formatting improvements (RuboCop compliance)

## [1.5.0] - 2026-01-25

### Added
- Docker Compose test environment setup (#84)
- Support for `then` expression emission (#80)
- CI support for Ruby 3.4 and Ruby 4 (#82)

### Changed
- Upgrade Magnus (Rust-Ruby FFI library) (#83)
- Optimize Docker build with multi-stage and caching (#84)
- Upgrade unicode-emoji dependency

### Fixed
- Preserve heredoc content and closing identifier (#81)
- Fix `rescue`/`ensure` clauses being deleted inside `do...end` blocks (#78)
- Fix inline comment node handling (#77)
- Fix BTreeMap range error (Issue #71)

## [1.4.1] - 2026-01-17

### Fixed
- Fixed comment positioning issue where standalone comments before `end` statements were incorrectly attached to previous code lines
- Improved comment semantic preservation to maintain developer's original placement intent
- Enhanced standalone comment detection logic to distinguish between inline and independent comments

## [1.4.0] - 2026-01-17

### Added
- New `rfmt_fast` executable for optimized performance
- Automatic parallel processing detection logic  
- Enhanced logging and summary display functionality
- CLI option mapping for `-v/--version` commands

### Fixed
- Fixed `-v` flag incorrectly triggering format instead of showing version
- Fixed `--diff` option dependency issues (added `diffy` and `diff-lcs` to gemspec)
- CLI option conflicts between verbose and version flags

### Changed
- Updated performance benchmarks documentation
- Code formatting improvements with Rubocop compliance
- Dependencies alphabetically sorted in gemspec

## [1.3.4] - 2026-01-17

### Added
- New `rfmt_fast` executable for optimized performance
- Automatic parallel processing detection logic
- Enhanced logging and summary display functionality

### Changed  
- Optimize logging and summary display performance
- Improve parallel execution logic with automatic detection
- Update README with new features and usage examples
- Code formatting improvements with Rubocop compliance

### Fixed
- Logger optimization to reduce overhead
- Parallel processing logic refinements

## [1.3.3] - 2026-01-17

### Fixed
- Add native extension loader for Ruby 3.3+ compatibility (#65)
  - Resolves LoadError on Ruby 3.3+ arm64-darwin systems
  - Implements dynamic path resolution for version-specific directories

### Changed
- Remove unnecessary String clones in comment emission (performance optimization)
- Remove debug logs and obvious comments from codebase
- Update .gitignore with development artifacts

## [1.3.2] - 2026-01-09

### Added
- Implement `std::str::FromStr` trait for `NodeType`
- Unit tests for validation module

### Changed
- Use serde enum for comment type deserialization (type-safe JSON parsing)
- Convert recursive `find_last_code_line` to iterative approach (prevent stack overflow)
- Use BTreeMap index for comment lookup in `emit_statements` (O(n) → O(log n))

### Fixed
- Remove panic-prone `unwrap()` on Mutex lock in logger (prevent Ruby VM crash)

## [1.3.1] - 2026-01-08

### Added
- Dedicated emitters for SingletonClassNode and pattern matching (CaseMatchNode, InNode)
- Literal and pattern match node support
- NoKeywordsParameterNode support

### Changed
- Performance: Comment lookup optimized with BTreeMap index (O(n) → O(log n))
- Performance: HashSet for comment tracking (O(n) → O(1) contains check)
- Performance: Cached indent strings to avoid repeated allocations

### Fixed
- DefNode parameter handling and missing node types
- Deep nest JSON parse error (max_nesting: false)

## [1.3.0] - 2026-01-07

### Added
- Precompiled native gem support for multiple platforms:
  - Linux x86_64 (glibc and musl)
  - Linux aarch64 (glibc and musl)
  - macOS x86_64 (Intel) and arm64 (Apple Silicon)
  - Windows x64
- Users no longer need Rust toolchain (cargo) to install rfmt
- GitHub issue and PR templates

### Changed
- Release workflow now uses `oxidize-rb/actions/cross-gem` for cross-compilation
- gemspec updated to exclude compiled artifacts from source gem

### Fixed
- CI cross-compile compatibility: Downgrade Cargo.lock to version 3 for older Cargo
- Remove `.ruby-version` from repository to avoid rbenv errors in CI containers

## [1.2.7] - 2026-01-04

### Changed
- Remove OpenSSL dependency: Use mtime instead of SHA256 hash for cache invalidation

## [1.2.6] - 2026-01-04

### Changed
- Version bump

## [1.2.5] - 2026-01-04

### Fixed
- Fix trailing comments on `end` keyword (e.g., `end # rubocop:disable`)
- Fix block internal comments being moved outside the block
- Fix blank line preservation between code and comments inside blocks
- Fix leading blank line being added to comment-only files

## [1.2.4] - 2026-01-04

### Fixed
- Fix comment indent space handling

## [1.2.3] - 2026-01-04

### Fixed
- Fix migration file formatting (`emit_rescue` handling for rescue blocks)

## [1.2.2] - 2026-01-04

### Fixed
- Ruby 3.4.1 compatibility: Use `OpenSSL::Digest::SHA256` instead of `Digest::SHA2` to avoid `metadata is not initialized properly` error in Ruby 3.4.1

## [1.2.1] - 2026-01-04

### Fixed
- Ruby 3.4 compatibility: Fix `Digest::SHA256::metadata is not initialized properly` error by using `Digest::SHA2.new(256)` instead of `Digest::SHA256`

## [1.2.0] - 2026-01-04

### Added
- Loop node types support (`for`, `while`, `until`)
- Case/When statement support
- Ensure and Lambda node support
- Begin/End block handling for explicit `begin...end` blocks
- High-priority node types support
- Medium-priority node types support
- Prism supported node viewer task

### Changed
- Consolidated and simplified test suite

### Fixed
- Exclude `.DS_Store` from Git tracking (@topi0247)
- Repository URL changed from `fujitanisora` to `fs0414` (@topi0247)
- End line space handling
- Comment location fix
- End expression indent fix
- Begin formatting fix

## [1.1.0] - 2025-12-12

### Added
- Editor integration (Ruby LSP support)
- Required/Optional keyword parameter node type support

### Fixed
- Migration file superclass corruption (ActiveRecord::Migration[8.1] etc.)

### Changed
- Removed unused scripts and test files (reduced Ruby code by ~38%)

## [1.0.0] - 2025-12-11

### Breaking Changes
- First stable release (v1.0.0)

### Added
- Neovim integration: format-on-save support with autocmd configuration

### Changed
- Set JSON as default output format
- Updated Japanese documentation
- Code formatting improvements

### Fixed
- TOML configuration parsing fix
- Logger initialization fix

## [0.5.0] - 2025-12-07

### Changed
- Synchronized markdown command documentation
- Added project logo

### Fixed
- Removed unnecessary exec command

## [0.4.1] - 2025-11-28

### Fixed
- CLI exec message output optimization for better user experience
- RuboCop compliance issues resolved

### Changed
- Improved output formatting with colored success/failure messages
- Debug logs now only shown with `--verbose` flag or debug environment variables
- Enhanced progress indicators during file processing

## [0.4.0] - 2025-11-26

### Added
- Verbose mode option (`--verbose` flag) for detailed output during formatting
- Git commit hook configuration with Lefthook integration for automatic formatting
- RubyGems badge and installation instructions in README

### Changed
- Improved documentation structure and readability in user guides (English and Japanese)
- Enhanced logging system with verbose output support
- Updated benchmark documentation in README

### Fixed
- Command formatting to execution conversion issues
- Documentation version command display
- Various code quality improvements based on Clippy suggestions

## [0.3.0] - 2025-11-25

### Changed
- **BREAKING**: Default configuration file name changed from `rfmt.yml` to `.rfmt.yml`
  - `rfmt init` now creates `.rfmt.yml` instead of `rfmt.yml`
  - Configuration file search order updated: `.rfmt.yml` > `.rfmt.yaml` > `rfmt.yml` > `rfmt.yaml`
  - This follows Ruby community conventions for hidden configuration files
  - Backward compatibility maintained: `rfmt.yml` is still supported
- Updated README.md to use `.rfmt.yml` in all examples and documentation
- Updated benchmark data with latest accurate measurements (3,241 lines, more realistic performance ratios)
- Removed exaggerated performance claims from README and documentation
- Simplified feature descriptions in README (removed Error Handling and Logging from Features section)

### Documentation
- Updated user guides (English and Japanese) to reflect `.rfmt.yml` as default
- Updated version information in documentation to 0.2.4 → 0.3.0
- Updated benchmark documentation with accurate data from latest measurements
- Added configuration verification examples in examples/ directory
- Improved Ruby API examples with clearer input/output distinction

## [0.2.4] - 2025-11-25

### Fixed
- Fixed if-else expression formatting

## [0.2.3] - 2025-01-25

### Added
- Configuration file (rfmt.yml) is now automatically loaded and applied during formatting
- Automatic config file discovery in current directory, parent directories, and home directory
- Support for custom indent_width and other formatting options via rfmt.yml

### Changed
- Default config file name changed from .rfmt.yml to rfmt.yml (hidden file to regular file)
- Backward compatibility maintained: .rfmt.yml is still supported with lower priority
- Config file search order: rfmt.yml > rfmt.yaml > .rfmt.yml > .rfmt.yaml
- README updated to remove exaggerated expressions and focus on factual, data-driven descriptions

## [0.2.2] - 2025-01-25

### Fixed
- Fixed blank line formatting to output single blank line instead of double blank lines

## [0.2.1] - 2025-01-25

### Fixed
- Fixed GitHub Actions release workflow bundler installation issue
- Resolved clippy warnings in Rust codebase
- Improved enum Default trait implementations using derive macros
- Added `#[cfg(test)]` attributes to test-only code

### Changed
- Updated release workflow to use `bundler-cache: true` for better dependency management

## [0.2.0] - 2025-01-25

### Added
- Security policy implementation with input validation and resource limits
- File size validation (default: 10MB max)
- Source code encoding validation
- Comprehensive error handling with sanitized error messages

### Changed
- Simplified RSpec test suite (reduced from ~200 to 7 essential tests)
- Removed redundant and duplicate tests
- Improved code organization and removed unnecessary comments
- Disabled Windows CI temporarily due to rb-sys compatibility issues

### Fixed
- Rust code formatting issues
- Removed phase-related comments and code noise
- Fixed import order and formatting inconsistencies

## [0.1.0] - 2025-09-08

- Initial release
