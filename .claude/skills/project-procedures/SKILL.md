---
name: project-procedures
description: >
  Step-by-step procedures for eetc-utils's recurring multi-step tasks: add a
  method to the EETC Data Hub client, add an environment variable, and release
  a new version to PyPI and crates.io together (TestPyPI and a dry run first,
  then production). Use before starting one of these tasks.
---

# EETC Utils: Procedures

## Add a method to the EETC Data Hub client

1. Add the method to `EETCDataClient` in
   `src/python/eetc_utils/clients/eetc_data.py`, next to the ones that hit the same
   kind of endpoint. Build the URL from `self.base_url`; never hardcode the
   host.
2. Route the call through `self._send_http_request()` for a read. For a write,
   follow the existing `save_*` methods: `requests.post` with the
   `EETC-API-Key` header, and chunk a list payload by `PRICE_BATCH_SIZE`.
3. Write the docstring in the file's existing style: `:param:` / `:return:` /
   `:raises:` lines, plus an `Example:` doctest line on public methods.
4. Add a fixture with a realistic payload to `src/python/tests/conftest.py` if the shape
   is new, following the `mock_*_data` naming.
5. Add tests to `src/python/tests/clients/test_eetc_data.py`, patching
   `eetc_utils.clients.eetc_data.requests.get` or `.requests.post`. Cover
   the success path, the parameters actually sent, and the `HTTPError` on a
   non-200.
6. Document the method under **API Clients** in `README.md` with a runnable
   example.
7. Run `make reformat-python` and `uv run pytest`.

## Add an environment variable

1. Read it where it is used, with a default:
   `os.environ.get("NAME", "<default>")`. Credentials stay constructor
   arguments — only `Engine` reads `EETC_API_KEY`, and the Anthropic key is the
   SDK's own fallback.
2. Document the name, its accepted values and its default under **Configuration
   → Environment Variables** in `README.md`.
3. Add it to the **Logging behaviour** concept in
   `.claude/skills/codebase-overview/SKILL.md` if it changes logging, or to the
   concept it belongs to.
4. Add a test that sets it with `monkeypatch.setenv` and asserts the behaviour
   change, as `src/python/tests/test_logging.py` does for `LOG_FORMAT` and `LOG_LEVEL`.
5. Never commit a value: `.pypirc` and `.crates-io-token` are the only
   credentials files and stay git-ignored.

## Release a new version to PyPI and crates.io

The Python package and the Rust crate always release together under one
version (CLAUDE.md Rule 11).

1. Make sure `make test-python` and `make test-rust` are green and the working
   tree is clean.
2. Bump `version` to the same number in the `[project]` section of
   `pyproject.toml` and the `[package]` section of `Cargo.toml` (semver: patch
   for a fix, minor for a new public function or client method, in either
   half). Let `cargo` refresh `Cargo.lock`.
3. Update `README.md` if the public API changed, and run `make reformat-python`
   and `make reformat-rust`.
4. Commit the bump as `chore: release <version>` (see
   `anorak:git-conventions`).
5. Check that `.pypirc` exists in the repo root with `[testpypi]` and `[pypi]`
   token sections — the Makefile greps the token out of it — and that
   `.crates-io-token` exists there, holding only the crates.io token. Do not
   read or print either file.
6. Publish to TestPyPI first: `make publish-package-on-pypi-test`. It wipes
   `dist/`, runs `uv build` and uploads to the `testpypi` index.
7. Install from TestPyPI into a throwaway environment and import the changed
   module to confirm the sdist is usable.
8. Run `make publish-crate-on-crates-io-test` (a `cargo publish --dry-run`)
   and fix anything it reports before publishing either package.
9. Publish for real: `make publish-package-on-pypi`, then
   `make publish-crate-on-crates-io`, which passes `.crates-io-token` to
   `cargo publish` as `CARGO_REGISTRY_TOKEN`.
10. Tag the release once (`git tag v<version>`) and push the tag.
