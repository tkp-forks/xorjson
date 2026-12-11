# Cargo commands run here need the same environment that pyproject.toml passes to
# the wheel build: the free-threaded opt-in checked by build.rs, and linking the
# Python import library on Windows for the private _PyDict_* functions.
export XORJSON_BUILD_FREETHREADED := 1
export PYO3_USE_RAW_DYLIB := 0

.PHONY: requirements develop build
requirements:  ## install required dev dependencies
	rustup component add rustfmt
	rustup component add clippy
	cargo install --locked cargo-nextest

develop: requirements  ## install required dev dependencies

build:  ## build release
	cargo build --release --workspace

.PHONY: lint lints fix format
lint:  ## run Clippy for linting, rustfmt for autoformat checks
	cargo clippy --workspace
	cargo fmt --all -- --check
# alias
lints: lint

fix:  ## fix code with rustfmt
	cargo fmt --all
#alias
format: fix

.PHONY: check checks
check:
	cargo check --workspace
# alias
checks: check

.PHONY: test tests test-ci tests-ci
test:  ## run the tests
	cargo nextest run --workspace --no-tests=pass

# alias
tests: test

# The crate has no Rust unit tests (see test = false in Cargo.toml); coverage comes from the Python suite.
coverage: test

.PHONY: dist publish
dist:  ## package the crate (not published to crates.io)
	cargo package --allow-dirty --no-verify

publish:  ## the crate is not published to crates.io
	@echo "xorjson is distributed as a Python package only"

# Thanks to Francoise at marmelab.com for this
.DEFAULT_GOAL := help
help:
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "\033[36m%-30s\033[0m %s\n", $$1, $$2}'

print-%:
	@echo '$*=$($*)'
