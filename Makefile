# --- Python package (src/python/) ---

install-python-requirements:
	uv sync

update-python-requirements:
	uv lock --upgrade
	uv sync

reformat-python:
	uv run ruff format .

lint-python:
	uv run ruff check .
	uv run mypy

test-python:
	uv run pytest

build-python:
	rm -rf dist
	uv build

publish-package-on-pypi-test: build-python
	UV_PUBLISH_TOKEN=$$(grep -A 3 "\[testpypi\]" .pypirc | grep "password" | awk '{print $$3}') uv publish --index testpypi

publish-package-on-pypi: build-python
	UV_PUBLISH_TOKEN=$$(grep -A 3 "\[pypi\]" .pypirc | grep "password" | awk '{print $$3}') uv publish

# --- Rust crate (src/rust/) ---

install-rust-requirements:
	cargo fetch

update-rust-requirements:
	cargo update

reformat-rust:
	cargo fmt

lint-rust:
	cargo clippy --all-targets -- -D warnings

test-rust:
	cargo test

# Builds the .crate that publishing would upload into target/package/; uploads nothing.
build-rust:
	cargo package --allow-dirty

publish-crate-on-crates-io-test:
	cargo publish --dry-run

publish-crate-on-crates-io:
	CARGO_REGISTRY_TOKEN=$$(cat .crates-io-token) cargo publish

# --- General ---

# Regenerates the vectors both test suites assert against.
generate-test-vectors:
	uv run python scripts/generate_vectors.py
