install_python_requirements:
	uv sync

update_python_requirements:
	uv lock --upgrade
	uv sync

reformat_code:
	uv run ruff format .

publish_package_on_pypi_test:
	rm -rf dist
	uv build
	UV_PUBLISH_TOKEN=$$(grep -A 3 "\[testpypi\]" .pypirc | grep "password" | awk '{print $$3}') uv publish --index testpypi

publish_package_on_pypi:
	rm -rf dist
	uv build
	UV_PUBLISH_TOKEN=$$(grep -A 3 "\[pypi\]" .pypirc | grep "password" | awk '{print $$3}') uv publish

# --- Rust crate (rust/) ---

install_rust_requirements:
	cargo fetch --manifest-path rust/Cargo.toml

update_rust_requirements:
	cargo update --manifest-path rust/Cargo.toml

reformat_rust_code:
	cargo fmt --manifest-path rust/Cargo.toml

lint_rust_code:
	cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings

test_rust_code:
	cargo test --manifest-path rust/Cargo.toml

# Regenerates the vectors both test suites assert against.
generate_test_vectors:
	uv run python scripts/generate_vectors.py

publish_crate_on_crates_io_test:
	cargo publish --manifest-path rust/Cargo.toml --dry-run

publish_crate_on_crates_io:
	cargo publish --manifest-path rust/Cargo.toml
