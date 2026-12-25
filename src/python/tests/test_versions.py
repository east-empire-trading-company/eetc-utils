import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).parents[3]


# Both packages release together under one version (CLAUDE.md Rule 11).
def test_python_package_and_rust_crate_share_one_version():
    # given
    pyproject = tomllib.loads((REPO_ROOT / "pyproject.toml").read_text())
    cargo = tomllib.loads((REPO_ROOT / "Cargo.toml").read_text())

    # when
    python_version = pyproject["project"]["version"]
    rust_version = cargo["package"]["version"]

    # then
    assert python_version == rust_version
