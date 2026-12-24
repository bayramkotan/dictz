"""Tests for the packaging artifacts (PyInstaller spec, workflow YAML, scripts).

Platform-aware: Unix executable-bit checks are skipped on Windows because NTFS
does not carry that bit. YAML + spec parsing is done in Python so a broken
workflow file fails the test instead of silently waiting for CI.
"""
from __future__ import annotations

import ast
import os
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent


# --------------------------------------------------------------- spec file

def test_pyinstaller_spec_exists() -> None:
    spec = ROOT / "packaging" / "pyinstaller" / "dictz.spec"
    assert spec.is_file()


def test_pyinstaller_spec_parses_as_python() -> None:
    """The .spec file is Python; make sure it is syntactically valid."""
    spec = ROOT / "packaging" / "pyinstaller" / "dictz.spec"
    source = spec.read_text(encoding="utf-8")
    ast.parse(source)


def test_pyinstaller_spec_has_required_pieces() -> None:
    spec = (ROOT / "packaging" / "pyinstaller" / "dictz.spec").read_text(encoding="utf-8")
    # Entry point must be the absolute-import launcher, not dictz/__main__.py
    # (its relative import crashes a frozen binary on startup).
    assert 'SPEC_DIR / "launch_dictz.py"' in spec
    assert (ROOT / "packaging" / "pyinstaller" / "launch_dictz.py").is_file()
    # PyGlossary scans plugin .py files on disk, so they must be shipped as data
    assert "include_py_files=True" in spec
    # macOS bundle version is read from dictz/__init__.py, never hard-coded
    assert '"CFBundleShortVersionString": VERSION' in spec
    # Qt WebEngine — bundle fails to launch without this hidden import
    assert "QtWebEngineWidgets" in spec
    assert "QtWebEngineCore" in spec
    # PyGlossary plugin discovery via collect_submodules
    assert "collect_submodules" in spec
    assert "pyglossary.plugins" in spec
    # DSL sounds play in-app: QtMultimedia must be bundled, not excluded
    assert '"PySide6.QtMultimedia",' in spec.split("excludes = [")[0]
    assert '"PySide6.QtMultimedia",' not in spec.split("excludes = [")[1]
    # fuzzy search
    assert "rapidfuzz.process" in spec
    # macOS bundle definition
    assert "BUNDLE" in spec
    assert "com.bayramkotan.dictz" in spec


# ----------------------------------------------------------- build scripts

def test_appimage_builder_exists() -> None:
    sh = ROOT / "packaging" / "appimage" / "build_appimage.sh"
    assert sh.is_file()


@pytest.mark.skipif(os.name == "nt", reason="NTFS does not track Unix executable bits")
def test_appimage_builder_executable_on_unix() -> None:
    sh = ROOT / "packaging" / "appimage" / "build_appimage.sh"
    assert sh.stat().st_mode & 0o111, "build_appimage.sh must be executable on Unix"


def test_appimage_builder_has_shebang() -> None:
    sh = ROOT / "packaging" / "appimage" / "build_appimage.sh"
    first = sh.read_text(encoding="utf-8").splitlines()[0]
    assert first.startswith("#!"), f"missing shebang: {first!r}"
    assert "bash" in first, f"expected bash shebang, got {first!r}"


def test_build_scripts_exist() -> None:
    assert (ROOT / "scripts" / "build.sh").is_file()
    assert (ROOT / "scripts" / "build.ps1").is_file()


@pytest.mark.skipif(os.name == "nt", reason="NTFS does not track Unix executable bits")
def test_build_sh_executable_on_unix() -> None:
    sh = ROOT / "scripts" / "build.sh"
    assert sh.stat().st_mode & 0o111, "scripts/build.sh must be executable on Unix"


# -------------------------------------------------------- GitHub workflows

def _load_yaml(path: Path) -> dict:
    # yaml is a transitive dep via pyglossary — in case it isn't, skip gracefully
    try:
        import yaml  # type: ignore
    except ImportError:
        pytest.skip("PyYAML not installed; skip YAML structural checks")
    return yaml.safe_load(path.read_text(encoding="utf-8"))


CI_YML = ROOT / ".github" / "workflows" / "ci.yml"


def test_single_workflow_file() -> None:
    """Only one workflow file — ci.yml — carries lint/test/build/release."""
    wf_dir = ROOT / ".github" / "workflows"
    yml_files = sorted(p.name for p in wf_dir.glob("*.yml"))
    assert yml_files == ["ci.yml"], (
        f"expected a single ci.yml workflow, found: {yml_files}"
    )


def test_ci_workflow_is_valid_yaml() -> None:
    _load_yaml(CI_YML)


def test_ci_workflow_builds_three_platforms_on_tag() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    for runner in ("ubuntu-22.04", "windows-latest", "macos-latest"):
        assert runner in text, f"ci.yml does not include {runner}"


def test_ci_workflow_never_uses_starved_intel_mac_runner() -> None:
    """macos-13 jobs never get a runner on public repos and block the release."""
    text = CI_YML.read_text(encoding="utf-8")
    assert "macos-13" not in text


def test_nothing_in_the_release_waits_for_a_mac() -> None:
    """GitHub often has no Mac to give (since 2026-11): five Mac jobs in the
    release path held 0.4.3 back. One job after the release does it all."""
    jobs = _load_yaml(CI_YML)["jobs"]
    on_mac = [n for n, j in jobs.items() if "macos" in str(j.get("runs-on")) + str(j.get("strategy"))]
    assert on_mac == ["macos"]
    assert jobs["macos"]["needs"] == "github-release" and jobs["macos"]["continue-on-error"] is True
    for name, job in jobs.items():
        needs = job.get("needs") or []
        assert "macos" not in ([needs] if isinstance(needs, str) else needs), name
    steps = str(jobs["macos"]["steps"])
    for file in ("dictz-macos-arm64.zip", "dictz-rs-macos-arm64.tar.gz"):
        assert f"{file} --clobber" in steps


def test_ci_workflow_selftests_every_binary() -> None:
    """Every frozen binary is executed with --selftest before it is shipped."""
    text = CI_YML.read_text(encoding="utf-8")
    assert "./dist/dictz/dictz --selftest" in text                       # Linux
    assert "dist/dictz.app/Contents/MacOS/dictz --selftest" in text      # macOS
    assert '"dist\\dictz\\dictz.exe" -ArgumentList "--selftest"' in text  # Windows
    assert ".AppImage --selftest" in text                                # AppImage
    assert "dictz --selftest" in text                                    # pip install


def test_ci_workflow_publishes_to_pypi_and_npm_without_a_token() -> None:
    """PyPI and npm trust this workflow (Trusted Publishing, OIDC): the npm
    token kept asking for a one-time password (0.4.1) and the PyPI token had
    stopped working on release day (0.4.3, 403). No GitHub environment: the
    publishers on both sites name none. crates.io keeps its API token."""
    text = CI_YML.read_text(encoding="utf-8")
    assert "PYPI_API_TOKEN" not in text
    assert "secrets.CARGO_REGISTRY_TOKEN" in text
    assert "environment:" not in text
    jobs = _load_yaml(CI_YML)["jobs"]
    with_oidc = [n for n, j in jobs.items() if (j.get("permissions") or {}).get("id-token") == "write"]
    assert with_oidc == ["publish-pypi", "publish-npm"]
    assert text.count("id-token: write") == 2
    upload = [s for s in jobs["publish-pypi"]["steps"] if "pypi-publish" in str(s.get("uses"))]
    assert len(upload) == 1 and "password" not in upload[0]["with"]


def test_ci_workflow_preflight_fails_fast_on_missing_secrets() -> None:
    data = _load_yaml(CI_YML)
    assert "preflight" in data["jobs"]
    assert "preflight" in data["jobs"]["publish-pypi"]["needs"]
    assert "preflight" in data["jobs"]["publish-crates"]["needs"]


def test_ci_workflow_runs_pyinstaller() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    assert "pyinstaller" in text.lower()


def test_ci_workflow_runs_once_per_release() -> None:
    """Only tag pushes trigger CI, so a release (main + tag push) is ONE run.

    GitHub emits a separate push event per ref; triggering on branch pushes
    as well produced two runs for every release.
    """
    data = _load_yaml(CI_YML)
    # PyYAML parses the bare key `on` as boolean True
    triggers = data.get("on", data.get(True))
    # v* = a release; data-* = only the dictz-data jobs (0.2.9)
    assert triggers["push"] == {"tags": ["v*", "data-*"]}, (
        f"push trigger must be tags-only, got {triggers['push']}"
    )
    assert "pull_request" in triggers
    assert "workflow_dispatch" in triggers


def test_ci_workflow_publishes_to_pypi() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    assert "pypa/gh-action-pypi-publish" in text
    assert "python -m build" in text


def test_ci_workflow_publishes_to_crates_io() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    assert "crates.io" in text.lower()
    assert "cargo publish" in text


def test_ci_workflow_builds_rust() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    assert "cargo check" in text
    assert "cargo test" in text


def test_ci_workflow_release_jobs_tag_gated() -> None:
    """Build + publish jobs are gated behind the tag ref."""
    text = CI_YML.read_text(encoding="utf-8")
    assert "if: startsWith(github.ref, 'refs/tags/v')" in text


# ------------------------------------------------------- Rust crate

def test_rust_cargo_toml_exists() -> None:
    assert (ROOT / "dictz-rs" / "Cargo.toml").is_file()


def test_rust_src_lib_exists() -> None:
    assert (ROOT / "dictz-rs" / "src" / "lib.rs").is_file()


def test_npm_version_matches_python() -> None:
    """npm/package.json downloads the release of its own version: it must be dictz's (0.3.9)."""
    import json

    from dictz import __version__
    pkg = json.loads((ROOT / "npm" / "package.json").read_text(encoding="utf-8"))
    assert pkg["name"] == "dictz-js" and pkg["version"] == __version__
    assert set(pkg["bin"]) == {"dictz", "dct"}


def test_rust_version_matches_python() -> None:
    """Python __version__ and Cargo.toml version must stay in sync."""
    from dictz import __version__
    cargo = (ROOT / "dictz-rs" / "Cargo.toml").read_text(encoding="utf-8")
    import re
    m = re.search(r'^version\s*=\s*"([^"]+)"', cargo, flags=re.MULTILINE)
    assert m, "Cargo.toml has no version line"
    assert m.group(1) == __version__, (
        f"Cargo.toml version {m.group(1)} != Python {__version__}"
    )


def test_rust_crate_is_a_full_application() -> None:
    """crates.io ships the Rust edition app (binary `dictz`), not a stub."""
    cargo = (ROOT / "dictz-rs" / "Cargo.toml").read_text(encoding="utf-8")
    assert '[[bin]]\nname = "dictz"' in cargo
    assert 'default = ["cli", "gui", "audio", "update", "scan", "center", "voice"]' in cargo
    assert '"src/completion/*.txt"' in cargo, "completion scripts are include_str!-ed"
    assert '"Cargo.lock"' in cargo, "Cargo.lock must be published (binary crate)"
    assert (ROOT / "dictz-rs" / "Cargo.lock").is_file()
    src = ROOT / "dictz-rs" / "src"
    for module in ("stardict.rs", "dsl.rs", "babylon.rs", "index.rs", "history.rs",
                   "fuzzy.rs", "media.rs", "query.rs", "selftest.rs", "main.rs",
                   "cli.rs", "updater.rs", "settings.rs", "shortcuts.rs", "html.rs",
                   "instance.rs", "scantext.rs", "hotkeys.rs", "icon.rs", "gui/services.rs", "gui/window.rs",
                   "gui/app.rs", "gui/prefs_window.rs", "gui/render.rs", "gui/center.rs", "cli_center.rs",
                   "center/adapters.rs", "center/catalog.rs", "center/install.rs", "center/transfer.rs",
                   "center/sources.rs", "center/languages.json", "voices.rs", "voices.json", "gui/voice.rs"):
        assert (src / module).is_file(), f"dictz-rs/src/{module} missing"


def test_rust_target_dir_ignored() -> None:
    assert "dictz-rs/target/" in (ROOT / ".gitignore").read_text(encoding="utf-8")


def test_binary_samples_marked_binary() -> None:
    attrs = (ROOT / ".gitattributes").read_text(encoding="utf-8")
    for pattern in ("*.dsl binary", "*.bgl binary", "*.zip binary"):
        assert pattern in attrs


def test_ci_builds_and_selftests_rust_binaries() -> None:
    data = _load_yaml(CI_YML)
    job = data["jobs"]["build-rust-binaries"]
    artifacts = {inc["artifact"] for inc in job["strategy"]["matrix"]["include"]}
    assert artifacts == {"dictz-rs-linux-x86_64", "dictz-rs-windows-x86_64"}  # macOS: its own job
    text = CI_YML.read_text(encoding="utf-8")
    assert "./dictz-rs/target/release/dictz --selftest" in text
    assert '"dictz-rs\\target\\release\\dictz.exe" -ArgumentList "--selftest"' in text
    assert "build-rust-binaries" in data["jobs"]["github-release"]["needs"]


def test_ci_installs_alsa_for_rust() -> None:
    data = _load_yaml(CI_YML)
    for job in ("rust", "publish-crates", "build-rust-binaries"):
        steps = data["jobs"][job]["steps"]
        assert any("libasound2-dev" in str(st.get("run", "")) for st in steps), job
    assert "cargo publish --locked" in CI_YML.read_text(encoding="utf-8")


def test_rust_license_matches_python() -> None:
    cargo = (ROOT / "dictz-rs" / "Cargo.toml").read_text(encoding="utf-8")
    assert 'license = "GPL-3.0-or-later"' in cargo


def test_ci_workflow_covers_multiple_python_versions() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    present = sum(1 for v in ("3.10", "3.11", "3.12", "3.13") if f"'{v}'" in text)
    assert present >= 3, f"ci.yml should exercise 3+ Python versions, found {present}"


def test_ci_workflow_tests_python_314() -> None:
    """3.14 moved `_compression` (PyGlossary's Babylon plugin) — keep it tested."""
    assert "'3.14'" in CI_YML.read_text(encoding="utf-8")
    assert "Python :: 3.14" in (ROOT / "pyproject.toml").read_text(encoding="utf-8")


def test_both_editions_have_the_same_cli_modules() -> None:
    assert (ROOT / "dictz" / "cli.py").is_file()
    assert (ROOT / "dictz" / "core" / "updater.py").is_file()
    assert (ROOT / "dictz-rs" / "src" / "cli.rs").is_file()
    assert (ROOT / "dictz-rs" / "src" / "updater.rs").is_file()


def test_ci_workflow_covers_all_three_oses() -> None:
    text = CI_YML.read_text(encoding="utf-8")
    assert "ubuntu" in text and "windows" in text and "macos" in text


def test_ci_workflow_sets_offscreen_qt() -> None:
    """Qt must start headlessly on CI — otherwise QWidget tests crash."""
    text = CI_YML.read_text(encoding="utf-8")
    assert "QT_QPA_PLATFORM" in text
    assert "offscreen" in text


# ------------------------------------------------------------- docs

def test_packaging_doc_exists() -> None:
    assert (ROOT / "docs" / "PACKAGING.md").is_file()


def test_changelog_mentions_current_version() -> None:
    from dictz import __version__
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    assert f"[{__version__}]" in text, (
        f"CHANGELOG.md has no [{__version__}] section"
    )


def test_private_notes_are_never_committed() -> None:
    """TODO.md and the handoff are private notes: git-ignored, not in the sdist."""
    ignored = (ROOT / ".gitignore").read_text(encoding="utf-8").splitlines()
    assert "TODO.md" in ignored and "docs/dictz_Handoff.md" in ignored
    manifest = (ROOT / "MANIFEST.in").read_text(encoding="utf-8")
    assert "TODO.md" not in manifest and "Handoff" not in manifest


def test_license_is_gpl3() -> None:
    text = (ROOT / "LICENSE").read_text(encoding="utf-8")
    assert "GNU GENERAL PUBLIC LICENSE" in text
    assert "Version 3" in text


# ---------------------------------------------------------- environment

def test_python_version_floor_matches_pyproject() -> None:
    if sys.version_info < (3, 11):
        pytest.skip("tomllib requires Python 3.11+")
    import tomllib
    data = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    requires = data["project"]["requires-python"]
    assert requires.startswith(">="), f"unexpected requires-python: {requires}"


def test_scan_popup_modules_in_both_editions() -> None:
    """v0.0.8: scan popup, instance protocol, hotkeys — Python and Rust."""
    for f in ("dictz/core/instance.py", "dictz/core/scantext.py", "dictz/core/hotkeys.py",
              "dictz/ui/scan_popup.py", "dictz/ui/scanner.py"):
        assert (ROOT / f).is_file(), f
    py = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
    assert "python-xlib" in py, "Linux global hotkeys (XGrabKey) need python-xlib"
    spec = (ROOT / "packaging" / "pyinstaller" / "dictz.spec").read_text(encoding="utf-8")
    assert 'collect_submodules("Xlib")' in spec


def test_actions_runs_are_named_version_first() -> None:
    """Every run in the Actions list reads "vX.Y.Z: <short title>"; a wrong or long title fails."""
    ci = CI_YML.read_text(encoding="utf-8")
    assert "\nrun-name:" not in ci, "run-name from head_commit.message shows the whole commit body"
    assert "${#title} -gt 72" in ci
    assert "Check the tagged commit is the release commit" in ci


def test_short_name_dct_is_installed() -> None:
    py = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
    assert 'dct = "dictz.app:main"' in py
    cargo = (ROOT / "dictz-rs" / "Cargo.toml").read_text(encoding="utf-8")
    assert 'name = "dct"' in cargo and (ROOT / "dictz-rs" / "src" / "bin" / "dct.rs").is_file()


def test_interface_languages_are_packaged() -> None:
    cargo = (ROOT / "dictz-rs" / "Cargo.toml").read_text(encoding="utf-8")
    assert '"src/i18n/catalog.json"' in cargo and '"src/flags/*.png"' in cargo
    spec = (ROOT / "packaging" / "pyinstaller" / "dictz.spec").read_text(encoding="utf-8")
    assert 'collect_data_files("dictz", includes=["resources/**/*"])' in spec
    assert "recursive-include dictz/resources *" in (ROOT / "MANIFEST.in").read_text(encoding="utf-8")


def test_data_tag_runs_only_the_data_jobs() -> None:
    """A data-* tag builds the Wiktionary dictionaries and nothing else."""
    jobs = _load_yaml(CI_YML)["jobs"]
    assert "refs/tags/data-" in jobs["lint"]["if"]
    for name in ("data-build", "data-catalog"):
        assert "refs/tags/data-" in jobs[name]["if"]
    for name, job in jobs.items():
        if name.startswith("data-") or name == "lint":
            continue
        needs = job.get("needs") or []
        needs = [needs] if isinstance(needs, str) else needs
        assert needs or "refs/tags/v" in str(job.get("if", "")), f"{name} would run for a data-* tag"


# --- line endings: the bytes a file arrives with ----------------------------------
def test_byte_compared_files_are_pinned_to_one_line_ending():
    """⚠️ Git for Windows checks text out with CRLF by default.

    serve.html reached the Windows runner 77 bytes longer than it left
    the repository, so both editions hashed it to b9c3970d… against a
    golden of c32cdfd7… — and the Linux jobs stayed green. A failure that
    appears on one platform only, reads like a code change, and is in
    fact a checkout setting, costs an afternoon every time.

    Every extension here is either compared byte for byte between the two
    editions, embedded with include_str! at compile time, or recorded as
    a hash in a golden file.
    """
    text = (ROOT / ".gitattributes").read_text(encoding="utf-8")
    pinned = {line.split()[0] for line in text.splitlines()
              if line.strip() and not line.startswith("#")
              and "eol=lf" in line}
    for pattern in ("*.html", "*.svg", "*.json", "*.txt", "*.rs", "*.py"):
        assert pattern in pinned, f"{pattern} is not pinned to eol=lf"


def test_no_file_in_the_repository_carries_crlf():
    """The attribute only helps files that are stored with LF in the
    first place; one committed with CRLF is converted by nobody."""
    import subprocess

    listed = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT,
                            capture_output=True, check=True).stdout
    names = [n.decode() for n in listed.split(b"\0") if n]

    # ⚠️ Asked of git, not of a list of extensions kept here. A list in
    # this file is a second copy of .gitattributes, and the copy that
    # goes stale is this one — which would then pass while the real
    # attribute was missing. git answers for the file in front of it.
    marked = subprocess.run(["git", "check-attr", "--stdin", "-z", "text"],
                            cwd=ROOT, input="\0".join(names).encode(),
                            capture_output=True, check=True).stdout
    fields = marked.split(b"\0")
    binary = {fields[i].decode() for i in range(0, len(fields) - 2, 3)
              if fields[i + 2] == b"unset"}

    offenders = []
    for name in names:
        path = ROOT / name
        if name in binary or not path.is_file():
            continue
        try:
            if b"\r\n" in path.read_bytes():
                offenders.append(name)
        except OSError:
            continue
    assert offenders == [], (
        "stored with CRLF, and not marked binary in .gitattributes: "
        f"{offenders[:10]}")


def test_the_release_job_waits_for_the_binaries_it_publishes():
    """⚠️ The GitHub Release job used to run whenever publishing was
    switched off, whatever had happened to the builds. A failing test
    skipped every build job, nothing was uploaded, and the release step
    died on "find: 'artifacts': No such file or directory" — a message
    that says nothing about the test that failed, and the one people read
    first."""
    text = (ROOT / ".github" / "workflows" / "ci.yml").read_text(
        encoding="utf-8")
    start = text.index("Publish GitHub Release")
    block = text[start:start + 1400]
    assert "needs.build-binaries.result == 'success'" in block
    assert "needs.build-rust-binaries.result == 'success'" in block


def test_an_empty_artifact_download_says_what_actually_went_wrong():
    text = (ROOT / ".github" / "workflows" / "ci.yml").read_text(
        encoding="utf-8")
    assert "no build artifacts were uploaded" in text
