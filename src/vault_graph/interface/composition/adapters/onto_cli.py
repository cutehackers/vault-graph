"""Run `onto` (packages/ontology-extraction) as the document extractor of the concept dictionary.

`onto extract` reads documents with the local model behind `llama-server` and writes ``ontology.json``
(entities and relationships with evidence quotes) into an output folder. vault-graph never imports the
package: it runs the `onto` command and reads that file. `onto` has no path that sends a document to
a hosted model, so neither does this adapter.

The extracted concept graph of a Vault is kept as one JSON file under ``<graph-home>/concepts/graphs/``
(``ConceptGraphStore``). It is rebuilt from documents, never from the Vault, and holds no Vault text
other than the evidence quotes.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from vault_graph.operation.concepts.concept_graph import empty_extraction

ONTO_COMMAND = "onto"
ONTO_INSTALL_HINT = (
    "The `onto` command is not installed. Install it from this repository: "
    "`uv tool install ./packages/ontology-extraction`."
)
DEFAULT_ONTO_TIMEOUT_S = 6 * 60 * 60


@dataclass(frozen=True)
class OntoRun:
    """What one `onto extract` run gave. ``ontology`` is None when it failed, and ``problem`` says why."""

    ontology: Mapping[str, Any] | None
    model: str
    output: str
    problem: str | None = None


class OntoCli:
    def __init__(self, command: str = ONTO_COMMAND) -> None:
        self._command = command

    def extract(
        self,
        paths: Sequence[Path],
        out: Path,
        *,
        model: str | None = None,
        base_url: str | None = None,
        timeout_s: float = DEFAULT_ONTO_TIMEOUT_S,
    ) -> OntoRun:
        """Extract the documents into ``out`` and read ``out/ontology.json``. Never raises for a failed run."""
        executable = shutil.which(self._command)
        if executable is None:
            return OntoRun(None, model or "", "", ONTO_INSTALL_HINT)
        command = [executable, "extract", *(str(path) for path in paths), "--out", str(out), "--format", "json"]
        if model:
            command += ["--model", model]
        if base_url:
            command += ["--base-url", base_url]
        try:
            completed = subprocess.run(command, capture_output=True, text=True, timeout=timeout_s, check=False)
        except subprocess.TimeoutExpired:
            return OntoRun(None, model or "", "", f"`onto extract` did not finish in {int(timeout_s)} seconds.")
        except OSError as exc:
            return OntoRun(None, model or "", "", f"`onto extract` could not start: {exc}")
        output = "\n".join(part.strip() for part in (completed.stdout, completed.stderr) if part.strip())
        if completed.returncode != 0:
            return OntoRun(None, model or "", output, f"`onto extract` ended with exit code {completed.returncode}.")
        try:
            ontology = json.loads((out / "ontology.json").read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            return OntoRun(None, model or "", output, f"`onto extract` left no readable ontology.json: {exc}")
        if not isinstance(ontology, dict):
            return OntoRun(None, model or "", output, "ontology.json is not a JSON object.")
        return OntoRun(ontology, _model_of(out, model), output)


def _model_of(out: Path, fallback: str | None) -> str:
    try:
        report = json.loads((out / "report.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return fallback or ""
    model = report.get("model") if isinstance(report, dict) else None
    return model if isinstance(model, str) else fallback or ""


class ConceptGraphStore:
    """The extracted concept graph of each Vault, one JSON file per Vault root."""

    def __init__(self, graph_home: Path) -> None:
        self._folder = graph_home / "concepts" / "graphs"

    def path(self, vault_root: Path) -> Path:
        key = hashlib.sha256(str(vault_root.resolve()).encode("utf-8")).hexdigest()[:16]
        return self._folder / f"{key}.json"

    def work_folder(self, vault_root: Path) -> Path:
        """Where `onto` keeps its output and cache for this Vault, so a repeated run reuses finished parts."""
        return self._folder / f"{self.path(vault_root).stem}.onto"

    def read(self, vault_root: Path) -> dict[str, Any]:
        """The stored extraction, or an empty one when there is none or the file is broken."""
        try:
            loaded = json.loads(self.path(vault_root).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return empty_extraction()
        return loaded if isinstance(loaded, dict) else empty_extraction()

    def write(self, vault_root: Path, extraction: Mapping[str, Any]) -> None:
        """Replace the file in one step. Raises ``OSError`` when it cannot be written."""
        target = self.path(vault_root)
        target.parent.mkdir(parents=True, exist_ok=True)
        payload = {**extraction, "vault_root": str(vault_root.resolve())}
        handle, temporary = tempfile.mkstemp(dir=target.parent, prefix=target.name, suffix=".tmp")
        try:
            with os.fdopen(handle, "w", encoding="utf-8") as stream:
                json.dump(payload, stream, ensure_ascii=False, indent=2)
            os.replace(temporary, target)
        except OSError:
            Path(temporary).unlink(missing_ok=True)
            raise


__all__ = ["ONTO_INSTALL_HINT", "ConceptGraphStore", "OntoCli", "OntoRun"]
