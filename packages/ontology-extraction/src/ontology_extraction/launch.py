"""What `onto open` needs besides extracting and reviewing: the user's settings, where the
output goes, and a llama-server that is running while the command runs.

The settings are one TOML file, written once and used from every project:

    model = "gemma-4-31B-it-Q4_K_M"
    shadow_model = "Qwen3.5-27B-Q4_K_M"      # optional: the second model
    pipeline = "typed"
    base_url = "http://127.0.0.1:8080/v1"
    options = ["--trim", "kiwi"]              # optional: more `extract` options
    server = ["llama-server", "--models-dir", "~/llm/models", "--port", "8080", "--jinja"]
    data_dir = "~/onto-data"                  # optional: where results go

`server` is the command that starts llama-server. It is used only when nothing answers at
`base_url`, and a server started this way is stopped when the command ends.

Results go outside the project, one folder per project under the data folder:
`<data folder>/projects/<project name>-<hash of its path>/<document name>`. The project is
the git repository that holds the first document, or the folder the command runs in.
"""

from __future__ import annotations

import hashlib
import os
import subprocess
import tempfile
import time
import tomllib
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Literal

from pydantic import BaseModel, ConfigDict, ValidationError

DEFAULT_BASE_URL = os.environ.get("LLAMA_BASE_URL", "http://127.0.0.1:8080/v1")
# The second model that runs beside the main one. Set it once and every run uses it.
DEFAULT_SHADOW_MODEL = os.environ.get("ONTOLOGY_SHADOW_MODEL")


def settings_path() -> Path:
    return Path(os.environ.get("ONTO_CONFIG") or Path.home() / ".config" / "onto" / "config.toml")


class Settings(BaseModel):
    model_config = ConfigDict(extra="forbid")  # a misspelt key is reported, not ignored

    model: str = "local"
    shadow_model: str | None = DEFAULT_SHADOW_MODEL
    pipeline: Literal["concepts", "typed"] = "typed"
    base_url: str = DEFAULT_BASE_URL
    options: list[str] = []
    server: list[str] = []
    server_start_seconds: float = 120
    data_dir: str | None = None


def load_settings(path: Path | None = None) -> Settings:
    """The settings file, or the defaults when there is none. ValueError when it is wrong."""
    path = path or settings_path()
    if not path.exists():
        return Settings()
    try:
        return Settings.model_validate(tomllib.loads(path.read_text(encoding="utf-8")))
    except (tomllib.TOMLDecodeError, ValidationError) as e:
        raise ValueError(f"{path}: {e}") from e


def data_root(settings: Settings) -> Path:
    """`ONTO_DATA_DIR`, else `data_dir` from the settings, else `$XDG_DATA_HOME/onto`
    (`~/.local/share/onto` when that is not set)."""
    chosen = os.environ.get("ONTO_DATA_DIR") or settings.data_dir
    if chosen:
        return Path(chosen).expanduser()
    xdg = os.environ.get("XDG_DATA_HOME")
    return (Path(xdg) if xdg else Path.home() / ".local" / "share") / "onto"


def project_root(first_input: Path) -> Path:
    """The git repository that holds the document, or the folder the command runs in. A git
    worktree counts as the repository it was made from, so its results join that one's."""
    start = first_input if first_input.is_dir() else first_input.parent
    for folder in (start, *start.parents):
        if (folder / ".git").exists():
            return _main_worktree(folder)
    return Path.cwd().resolve()


def _main_worktree(folder: Path) -> Path:
    """In a linked worktree `.git` is a file, `gitdir: <repo>/.git/worktrees/<name>`, and that
    folder's `commondir` points to `<repo>/.git`. Anything else is its own repository."""
    marker = folder / ".git"
    if not marker.is_file():
        return folder
    text = marker.read_text(encoding="utf-8").strip()
    if not text.startswith("gitdir:"):
        return folder
    gitdir = (folder / text.removeprefix("gitdir:").strip()).resolve()
    commondir = gitdir / "commondir"
    if not commondir.is_file():  # a submodule: its own project
        return folder
    common = (gitdir / commondir.read_text(encoding="utf-8").strip()).resolve()
    return common.parent if common.name == ".git" else folder


def default_out(first_input: str, settings: Settings) -> Path:
    """`<data folder>/projects/<project>-<hash>/<name>`: named after the first document or
    folder given. The hash keeps two projects with the same folder name apart."""
    path = Path(first_input).resolve()
    project = project_root(path)
    digest = hashlib.sha256(str(project).encode("utf-8")).hexdigest()[:8]
    name = path.name if path.is_dir() else path.stem
    return data_root(settings) / "projects" / f"{project.name}-{digest}" / name


@contextmanager
def model_server(settings: Settings, answers: Callable[[], bool]) -> Iterator[None]:
    """Have a llama-server running inside the block. One that is already running is used and
    left alone. Otherwise the command from the settings starts one, and it is stopped after."""
    if answers():
        yield
        return
    if not settings.server:
        raise RuntimeError(
            f"nothing answers at {settings.base_url}. Start llama-server, or put the command "
            f"that starts it in {settings_path()} as `server = [...]`"
        )
    command = [os.path.expanduser(part) for part in settings.server]
    log = Path(tempfile.gettempdir()) / "onto-llama-server.log"
    with log.open("w", encoding="utf-8") as output:
        try:
            process = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT)
        except OSError as e:
            raise RuntimeError(f"cannot start {command[0]}: {e}") from e
        try:
            _wait_until(answers, process, settings.server_start_seconds, log)
            yield
        finally:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()


def _wait_until(
    answers: Callable[[], bool], process: subprocess.Popen[bytes], seconds: float, log: Path
) -> None:
    deadline = time.monotonic() + seconds
    while not answers():
        if process.poll() is not None:
            raise RuntimeError(f"llama-server stopped as it started. Its output is in {log}")
        if time.monotonic() > deadline:
            raise RuntimeError(f"llama-server did not answer within {seconds:.0f}s. See {log}")
        time.sleep(0.5)
