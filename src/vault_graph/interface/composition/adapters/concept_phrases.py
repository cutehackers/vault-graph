"""List of new concept phrases per Vault in `<graph-home>/concepts/new-phrases.json`.

Spec 2026-11-27-concept-dictionary-facts D9, I2, I6, F11, F13. The fact worker records each `new:` phrase the model
wrote (prefix already removed) with the part it came from. `vg concepts propose` reads the list, proposes phrases seen
in enough parts, and marks the phrases of each proposal with its review path and state.

Phrases that differ only in case or outer spaces are one phrase. A part counts once per phrase. Each Vault root has
its own list. The list is proposal material only: it never enters the concept dictionary, which comes from Vault pages
alone (I2). Skipping phrases equal to a dictionary name is the caller's rule.

File: `{"schema": "vault-graph-concept-phrases/1", "vaults": {"<vault root>": {"<key>": {"phrase", "parts",
"part_count", "example_fact", "state", "review_path"}}}}`. `phrase` is the first spelling seen, `parts` the part
paths in the order seen, `example_fact` the text of the first fact that used it. `state` is `new` until a proposal
is made, then `pending`, `rejected` or `accepted`, and `review_path` names the review item.

A broken file reads as an empty list with one warning line, and the next `record` writes a new file (F13). `record`
never raises: a failed write returns a warning line and the job still ends (I6).
"""

from __future__ import annotations

import json
import os
import tempfile
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

PHRASE_STATES = ("new", "pending", "rejected", "accepted")
"""`new` has no proposal yet. The other three follow the review item named by `review_path`."""

_FORMAT = "vault-graph-concept-phrases/1"


class _BrokenList(Exception):
    pass


@dataclass(frozen=True)
class NewPhrase:
    phrase: str
    parts: tuple[str, ...]
    example_fact: str
    state: str
    review_path: str | None

    @property
    def part_count(self) -> int:
        return len(self.parts)


def concept_phrases_path(graph_home: Path) -> Path:
    return graph_home / "concepts" / "new-phrases.json"


def phrase_key(phrase: str) -> str:
    """Key that makes phrases differing only in case or outer spaces the same phrase."""
    return phrase.strip().casefold()


class ConceptPhrases:
    def __init__(self, path: Path) -> None:
        self.path = path

    def read(self, vault_root: Path) -> tuple[list[NewPhrase], str | None]:
        """Phrases of one Vault, most parts first, and a warning line when the file is broken. Never raises."""
        try:
            vaults = self._load()
        except _BrokenList as exc:
            return [], str(exc)
        listed = list(vaults.get(_vault_key(vault_root), {}).values())
        listed.sort(key=lambda item: (-item.part_count, phrase_key(item.phrase)))
        return listed, None

    def record(self, vault_root: Path, part: str, phrases: Iterable[tuple[str, str]]) -> str | None:
        """Count `(phrase, fact text)` pairs seen in `part`. Returns a warning line, or None. Never raises."""
        warning: str | None = None
        try:
            vaults = self._load()
        except _BrokenList as exc:
            vaults = {}
            warning = str(exc)
        entries = vaults.setdefault(_vault_key(vault_root), {})
        changed = False
        for phrase, fact in phrases:
            spelling = phrase.strip()
            if not spelling:
                continue
            key = phrase_key(spelling)
            known = entries.get(key)
            if known is None:
                entries[key] = NewPhrase(spelling, (part,), fact, "new", None)
                changed = True
            elif part not in known.parts:
                entries[key] = NewPhrase(
                    known.phrase, (*known.parts, part), known.example_fact, known.state, known.review_path
                )
                changed = True
        if not changed and warning is None:
            return None
        try:
            self._save(vaults)
        except OSError as exc:
            return f"new concept phrases not saved to {self.path}: {exc.strerror or exc}"
        return warning

    def mark(self, vault_root: Path, phrases: Iterable[str], state: str, review_path: str | None) -> None:
        """Set the proposal state and review path of the given phrases. Unknown phrases are skipped.

        Raises `ValueError` for an unknown state and `OSError` when the file cannot be written.
        """
        if state not in PHRASE_STATES:
            raise ValueError(f"unknown phrase state {state!r}; expected one of {', '.join(PHRASE_STATES)}")
        try:
            vaults = self._load()
        except _BrokenList:
            vaults = {}
        entries = vaults.get(_vault_key(vault_root), {})
        changed = False
        for phrase in phrases:
            known = entries.get(phrase_key(phrase))
            if known is None:
                continue
            entries[phrase_key(phrase)] = NewPhrase(known.phrase, known.parts, known.example_fact, state, review_path)
            changed = True
        if changed:
            self._save(vaults)

    def _load(self) -> dict[str, dict[str, NewPhrase]]:
        try:
            raw = self.path.read_text(encoding="utf-8")
        except FileNotFoundError:
            return {}
        except (OSError, UnicodeDecodeError) as exc:
            raise _BrokenList(f"new concept phrase list cannot be read, starting empty: {self.path}") from exc
        try:
            return _vaults_from_payload(json.loads(raw))
        except (json.JSONDecodeError, ValueError, TypeError, KeyError) as exc:
            raise _BrokenList(f"new concept phrase list is broken, starting empty: {self.path}") from exc

    def _save(self, vaults: dict[str, dict[str, NewPhrase]]) -> None:
        payload = {
            "schema": _FORMAT,
            "vaults": {
                root: {
                    key: {
                        "phrase": item.phrase,
                        "parts": list(item.parts),
                        "part_count": item.part_count,
                        "example_fact": item.example_fact,
                        "state": item.state,
                        "review_path": item.review_path,
                    }
                    for key, item in entries.items()
                }
                for root, entries in vaults.items()
                if entries
            },
        }
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary: str | None = None
        try:
            with tempfile.NamedTemporaryFile(
                mode="w", encoding="utf-8", dir=self.path.parent, prefix=".new-phrases-", suffix=".tmp", delete=False
            ) as stream:
                temporary = stream.name
                json.dump(payload, stream, ensure_ascii=False, indent=2)
            os.replace(temporary, self.path)
            temporary = None
        finally:
            if temporary is not None and os.path.exists(temporary):
                os.unlink(temporary)


def _vault_key(vault_root: Path) -> str:
    return str(vault_root.resolve())


def _vaults_from_payload(payload: Any) -> dict[str, dict[str, NewPhrase]]:
    if not isinstance(payload, dict) or payload.get("schema") != _FORMAT:
        raise ValueError("unknown schema")
    vaults = payload["vaults"]
    if not isinstance(vaults, dict):
        raise ValueError("vaults is not an object")
    result: dict[str, dict[str, NewPhrase]] = {}
    for root, entries in vaults.items():
        if not isinstance(entries, dict):
            raise ValueError("vault entries are not an object")
        result[root] = {key: _phrase_from_entry(key, entry) for key, entry in entries.items()}
    return result


def _phrase_from_entry(key: str, entry: Any) -> NewPhrase:
    if not isinstance(entry, dict):
        raise ValueError("entry is not an object")
    phrase, parts, example, state, review_path = (
        entry["phrase"],
        entry["parts"],
        entry["example_fact"],
        entry["state"],
        entry["review_path"],
    )
    if not isinstance(phrase, str) or phrase_key(phrase) != key:
        raise ValueError("phrase does not match its key")
    if not isinstance(parts, list) or not parts or not all(isinstance(part, str) for part in parts):
        raise ValueError("parts is not a list of strings")
    if not isinstance(example, str) or state not in PHRASE_STATES:
        raise ValueError("bad example or state")
    if review_path is not None and not isinstance(review_path, str):
        raise ValueError("review_path is not a string")
    return NewPhrase(phrase, tuple(dict.fromkeys(parts)), example, state, review_path)
