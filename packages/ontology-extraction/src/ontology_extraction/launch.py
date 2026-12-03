"""What `onto open` needs besides extracting and reviewing: the user's settings, where the
output goes, and a llama-server that is running while the command runs.

The settings are one TOML file, written once and used from every project:

    model = "gemma-4-31B-it-Q4_K_M"
    shadow_model = "Qwen3.5-27B-Q4_K_M"      # optional: the second model
    pipeline = "typed"
    base_url = "http://127.0.0.1:8080/v1"
    options = ["--trim", "kiwi"]              # optional: more `extract` options
    server = ["llama-server", "--models-dir", "~/llm/models", "--port", "8080", "--jinja"]

`server` is the command that starts llama-server. It is used only when nothing answers at
`base_url`, and a server started this way is stopped when the command ends.
"""

from __future__ import annotations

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

OUTPUT_ROOT = Path(".vg") / "ontology"  # inside the project the command is run in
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


def load_settings(path: Path | None = None) -> Settings:
    """The settings file, or the defaults when there is none. ValueError when it is wrong."""
    path = path or settings_path()
    if not path.exists():
        return Settings()
    try:
        return Settings.model_validate(tomllib.loads(path.read_text(encoding="utf-8")))
    except (tomllib.TOMLDecodeError, ValidationError) as e:
        raise ValueError(f"{path}: {e}") from e


def default_out(first_input: str) -> Path:
    """`.vg/ontology/<name>`: named after the first document or folder given."""
    path = Path(first_input).resolve()
    return OUTPUT_ROOT / (path.name if path.is_dir() else path.stem)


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
