# CLAUDE.md

EETC Utils: a Python library of reusable quantitative-finance utilities —
Kelly sizing, GARCH volatility, Black-Scholes and GEX, HTTP clients for the
EETC Data Hub, EETC Notifications Manager and the Anthropic API, Cloud Logging
JSON output, and a strategy/backtesting framework. Published to PyPI as
`eetc-utils` and imported by East Empire Trading Company's trading services.

Public API documentation lives in `README.md`; the logging standard it
implements is in `docs/logging.md`.

## MANDATORY WORKFLOW RULES

YOU MUST follow these rules without exception:

**1. Plan before acting, and find files through the overview**
For any non-trivial task involving multiple steps, multiple files, or
architectural decisions: YOU MUST enter Plan Mode first. Load the
`codebase-overview` skill to understand the architecture before exploring
files. Form a plan and confirm the approach before writing any code. Do NOT
jump straight to implementation.
Whatever the task's size, load `codebase-overview` before you Glob or Grep for
where something lives: its File Index names every file in the repo. Search only
for what the index doesn't name, such as a call site or a symbol inside a file.

**2. Assess a suggested approach before you implement it**
When an issue, a ticket or a detailed prompt says *how* to solve something,
only its problem, constraints and acceptance criteria are binding; a suggested
approach, the files it names and the design it describes are suggestions.
Before writing code, check the approach: does it solve the whole problem, is
there a simpler or safer way, what could it break (other callers, existing
data, users). Say what you found and what you would do instead, and agree on
it first. Never follow a plan you believe is wrong to the letter.

**3. YOU MUST load and apply the python-code-style skill before writing any Python code**
Skill: `anorak:python-code-style`

**4. YOU MUST load and apply the python-tests skill before writing, editing, or generating tests**
Skill: `anorak:python-tests`

**5. This is a published library: treat the public API as a contract**
Anything importable from `eetc_utils` is used by other EETC services. Renaming
or removing a function, class, method or keyword argument, or changing a
return type, is a breaking change: keep the old name working or say plainly
that the version needs a major bump. New parameters are keyword arguments with
defaults.

**6. YOU MUST run /simplify once per task when it changes 100+ lines of production code**
Count only production code: source files, templates and front-end code, new
files included, but not tests, docs, lockfiles or generated files (check with
`git diff --numstat` plus untracked files). Once the implementation works and
reaches 100 lines, invoke the `/simplify` skill to review the changed code for
reuse, quality, and efficiency, fix any issues found, then re-run the affected
tests. Run it once per task, and skip it for smaller changes.

**7. YOU MUST offer a deterministic check when the user corrects you**
Skill: `anorak:correct`
After you fix what the user corrected, load the skill and offer the strongest
check that would have caught it — a type or API, a lint rule, a test or a hook
— proven to fail on the original mistake. Prose is for judgment calls only.

**8. YOU MUST keep the codebase-overview skill accurate**
Its File Index lists every file: when you add, remove, or rename one, update
its entry. `bash .claude/skills/codebase-overview/check-index.sh` reports what
is missing or stale (the anorak plugin also runs it when you finish a turn).
When a change reshapes a layer, module, data flow, external dependency,
environment variable, or test setup, update the overview's other sections too.
The overview says only what exists and where; commands, testing rules and
review rules go in this file, and a multi-step procedure goes in the
`project-procedures` skill, which loads only when that task comes up.

**9. YOU MUST load the git-conventions skill before creating a commit, and the create-pr skill before opening a PR**
Skills: `anorak:git-conventions` (commit messages, branch names),
`anorak:create-pr` (PR title, description, opening it)
Small project — work and commit directly on `master`. Only branch or open a PR
when the user explicitly asks.

**10. NEVER publish to PyPI or crates.io, or read `.pypirc` or `.crates-io-token`, on your own initiative**
`make publish-package-on-pypi`, `make publish-package-on-pypi-test` and
`make publish-crate-on-crates-io` are irreversible: a version number can never
be reused. Run one only when the user asks for that exact step, and follow
`project-procedures`. `.pypirc` and `.crates-io-token` hold the upload tokens
and are never read or printed.

**11. The Python package and the Rust crate share one version and release together**
`version` in `pyproject.toml` and in `Cargo.toml` is always the same number.
A release bumps both in one commit, publishes to both PyPI and crates.io, and
gets one `v<version>` tag. Never bump, publish or tag one without the other.
Follow `project-procedures`.

## Key Files

| File | Purpose |
|------|---------|
| `src/python/eetc_utils/clients/eetc_data.py` | the biggest file and the one most features touch: every EETC Data Hub read and write |
| `src/python/eetc_utils/finance.py` | Kelly sizing, GARCH volatility, DCF — the core math |
| `src/python/eetc_utils/options.py` | Black-Scholes, GEX, IV conversion |
| `src/python/eetc_utils/logging.py` | `configure_logging()` and the Cloud Logging JSON formatter |
| `src/python/tests/conftest.py` | every fixture; add new mock payloads here, not in the test file |
| `pyproject.toml` | version to bump on release (with `Cargo.toml`, Rule 11), deps, `uv_build` backend |
| `Makefile` | sync, upgrade, reformat, lint, test, build and publish targets for both halves |
| `README.md` | the public API documentation; update it whenever the API changes |
| `.pypirc` | PyPI upload tokens (secrets — DO NOT READ) |
| `.crates-io-token` | crates.io upload token (secret — DO NOT READ) |

## Project-Specific Commands

```bash
uv sync                           # install deps (= make install-python-requirements)
uv run pytest                     # run all tests
uv run pytest src/python/tests/test_finance.py          # run one test file
uv run pytest src/python/tests/clients/test_eetc_data.py::test_name   # run one test
make reformat-python              # ruff format over the repo
make update-python-requirements   # uv lock --upgrade && uv sync
uv run ruff check .                # lint (ruff.toml)
uv run ruff format .              # format (replaces black)
bash .claude/skills/codebase-overview/check-index.sh   # File Index is complete
```

Tests import `eetc_utils` directly, as callers do; `uv sync` installs it
editable from `src/python/`. All manifests sit at the root, so run `uv` and
`cargo` from there.

## Testing

- Mock: `eetc_utils.clients.eetc_data.requests.get` / `.requests.post`,
  `eetc_utils.clients.eetc_notifications.requests.post`, the `anthropic`
  SDK in `eetc_utils.clients.claude`, and
  `eetc_utils.finance.arch_model`. No test may make a real network call or
  fit a real GARCH model.
- Both suites run offline: the autouse `block_network` fixture in `conftest.py`
  fails any socket connect, and CI runs `cargo test` in a network namespace
  with only loopback.
- Rust: client tests point the client at an `httpmock` `MockServer` with
  `with_base_url`; strategy tests feed bars through `run_over_bars`; a doc
  example that calls an API is `no_run`.
- Fixtures go in `src/python/tests/conftest.py`. Client fixtures use the dummy
  `api_key` fixture; never a real key.
- A test that calls `configure_logging()` must request the
  `restore_root_logger` fixture — it mutates the root logger process-wide.
- Assert on the request too, not just the parsed result: the URL, the query
  params and the `EETC-API-Key` header.
- Financial math gets a test against a known value, plus the edge cases the
  formula breaks on (zero volatility, empty frame, negative time to expiry).

## Review Checklist

- Is the public API unchanged, or is the break called out? (Rule 5.)
- Does every new `EETCDataClient` method go through `_send_http_request` for
  reads, and send the `EETC-API-Key` header and chunk by `PRICE_BATCH_SIZE`
  for writes?
- Does a non-200 still raise `requests.HTTPError` rather than returning an
  empty frame?
- Is `README.md` updated for any public signature change?
- Are new env vars read with a default and documented in `README.md`?
- `Engine` (`strategy/engine.py`) and `BacktestEngine`
  (`strategy/backtesting/engine.py`) are near-identical: a fix to the bar loop,
  the `context` dict or the result files almost certainly belongs in both.
- No API key, token, `.pypirc` or `.crates-io-token` content in code, tests,
  logs or docs.
