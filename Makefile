# --- Python package (src/) ---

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

publish-package-on-pypi-test:
	rm -rf dist
	uv build
	UV_PUBLISH_TOKEN=$$(grep -A 3 "\[testpypi\]" .pypirc | grep "password" | awk '{print $$3}') uv publish --index testpypi

publish-package-on-pypi:
	rm -rf dist
	uv build
	UV_PUBLISH_TOKEN=$$(grep -A 3 "\[pypi\]" .pypirc | grep "password" | awk '{print $$3}') uv publish

# --- Rust crate (rust/) ---

install-rust-requirements:
	cargo fetch --manifest-path rust/Cargo.toml

update-rust-requirements:
	cargo update --manifest-path rust/Cargo.toml

reformat-rust:
	cargo fmt --manifest-path rust/Cargo.toml

lint-rust:
	cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings

test-rust:
	cargo test --manifest-path rust/Cargo.toml

publish-crate-on-crates-io-test:
	cargo publish --manifest-path rust/Cargo.toml --dry-run

publish-crate-on-crates-io:
	cargo publish --manifest-path rust/Cargo.toml

# --- General ---

# Regenerates the vectors both test suites assert against.
generate-test-vectors:
	uv run python scripts/generate_vectors.py
