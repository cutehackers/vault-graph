"""File and commit anchors for one exchange of a session part (spec 2026-11-26 v2 input 2, D3-D6, D9, I1-I3).

Anchors come from the exchange meta `files=`, the exchange text, the part `cwd` and the git repositories on disk,
never from the extractor's answer. The same part and the same disk state give the same anchors. Every anchor
follows contract `docs/contracts/vault-session-facts-v2.md` §2; an item that does not is left out alone.

A file anchor is `(repository id, path from the git root)` for a regular file that exists. A commit anchor is
`(repository id, full SHA)` for a hex word of the text that the repository resolves to one commit. The repositories
checked for commits are the file anchors' repositories in order, then the git root of the part `cwd`.

Every git command has a 5 second limit. When git is missing, fails or times out, only the anchors of that folder
or repository are missing: nothing here raises. `GitProbe` remembers its answers for one job, so the same folder
or repository is not asked twice.
"""

from __future__ import annotations

import os
import re
import subprocess
import unicodedata
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol
from urllib.parse import urlsplit

from vault_graph.operation.integration.vault_map import normalize_remote
from vault_graph.operation.scope.git_command import run_git

GIT_TIMEOUT_S = 5.0
SSH_TIMEOUT_S = 5.0
MAX_FILE_ANCHORS = 32
MAX_COMMIT_ANCHORS = 16
MAX_COMMIT_CANDIDATES = 256
MAX_REPO_ID_LENGTH = 128
MAX_PATH_LENGTH = 300

_REPO_SEGMENT = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")
_DRIVE = re.compile(r"[A-Za-z]:")
_HEX_WORD = re.compile(r"(?<![A-Za-z0-9_-])(?:[0-9a-f]{64}|[0-9a-f]{7,40})(?![A-Za-z0-9_-])")
_FULL_SHA = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
_LINE_BREAK_CATEGORIES = frozenset({"Cc", "Zl", "Zp"})
_SSH_SCHEMES = frozenset({"ssh", "git+ssh", "ssh+git"})


class GitRunner(Protocol):
    def __call__(
        self, folder: Path, *arguments: str, timeout_s: float | None = None, stdin: str | None = None
    ) -> str | None: ...


SshHostname = Callable[[str], str | None]
"""Real host name for an SSH host as written in a remote, or None when it cannot be resolved."""


@dataclass(frozen=True)
class FactAnchors:
    files: tuple[tuple[str, str], ...]
    """`(repository id, POSIX path from the git root)` pairs, at most 32, no repeats."""
    commits: tuple[tuple[str, str], ...]
    """`(repository id, full lowercase SHA)` pairs, at most 16, no repeats."""


def valid_repo_id(value: str) -> bool:
    """Contract §2 repository id: 1-128 characters, each `/` segment a letter or digit then `[A-Za-z0-9._-]`."""
    return 1 <= len(value) <= MAX_REPO_ID_LENGTH and all(
        _REPO_SEGMENT.fullmatch(segment) for segment in value.split("/")
    )


def valid_anchor_path(value: str) -> bool:
    """Contract §2 relative path: 1-300 characters, no `\\`, comma, control or line break characters, no outer
    spaces, no leading `/`, `~` or drive, and no empty, `.` or `..` segment."""
    if not 1 <= len(value) <= MAX_PATH_LENGTH or value != value.strip():
        return False
    if value.startswith(("/", "~")) or _DRIVE.match(value):
        return False
    if "\\" in value or "," in value:
        return False
    if any(unicodedata.category(character) in _LINE_BREAK_CATEGORIES for character in value):
        return False
    return all(segment not in {"", ".", ".."} for segment in value.split("/"))


def parse_ssh_hostname(output: str) -> str | None:
    """The value of the `hostname` line of `ssh -G` output, or None when there is none."""
    for line in output.splitlines():
        key, _, value = line.strip().partition(" ")
        if key.lower() == "hostname":
            value = value.strip()
            return value or None
    return None


def ssh_config_hostname(host: str) -> str | None:
    """Resolve an SSH host alias with `ssh -G <host>` (5 second limit). None when ssh is missing or fails."""
    if not host or host.startswith("-"):
        return None
    try:
        result = subprocess.run(
            ("ssh", "-G", host),
            check=False,
            capture_output=True,
            text=True,
            timeout=SSH_TIMEOUT_S,
            stdin=subprocess.DEVNULL,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if result.returncode != 0:
        return None
    return parse_ssh_hostname(result.stdout)


def repo_id(root: Path, *, ssh_hostname: SshHostname, run: GitRunner = run_git) -> str | None:
    """Repository id of the git root `root` (spec D4, D5).

    `origin` as `host/owner/name`, lowercase and without `.git`, with an SSH host alias resolved through
    `ssh_hostname`. Without a usable `origin` it is the git root folder name. None when neither fits the
    contract format.
    """
    url = run(root, "config", "--get", "remote.origin.url", timeout_s=GIT_TIMEOUT_S) or None
    if url is not None:
        from_origin = _origin_repo_id(url, root, ssh_hostname)
        if from_origin is not None:
            return from_origin
    return root.name if valid_repo_id(root.name) else None


def _origin_repo_id(url: str, root: Path, ssh_hostname: SshHostname) -> str | None:
    normalized = normalize_remote(url, root)
    if Path(normalized).is_absolute():
        return None
    host, _, path = normalized.partition("/")
    if _is_ssh_remote(url):
        host = ssh_hostname(host) or host
    value = f"{host}/{path}".lower()
    if value.endswith(".git"):
        value = value[: -len(".git")].rstrip("/")
    return value if valid_repo_id(value) else None


def _is_ssh_remote(url: str) -> bool:
    text = url.strip()
    if "://" in text:
        return urlsplit(text).scheme.lower() in _SSH_SCHEMES
    colon = text.find(":")
    return colon > 0 and "/" not in text[:colon]


def commit_candidates(text: str) -> list[str]:
    """Lowercase hex words of 7-40 or 64 characters holding a letter and a digit, first seen order, at most 256.

    A word next to a letter, digit, `_` or `-` is not a candidate, so UUID pieces and joined words drop out.
    """
    found: dict[str, None] = {}
    for match in _HEX_WORD.finditer(text):
        word = match.group()
        if word in found or word.isdigit() or not any(character.isdigit() for character in word):
            continue
        found[word] = None
        if len(found) == MAX_COMMIT_CANDIDATES:
            break
    return list(found)


class GitProbe:
    """Git answers for one job: git root per folder, repository id per root, commit lookups per root."""

    def __init__(self, *, ssh_hostname: SshHostname = ssh_config_hostname, run: GitRunner = run_git) -> None:
        self._run = run
        self._ssh_hostname = ssh_hostname
        self._roots: dict[Path, Path | None] = {}
        self._repo_ids: dict[Path, str | None] = {}
        self._hosts: dict[str, str | None] = {}
        self._commits: dict[Path, dict[str, str | None]] = {}

    def git_root(self, folder: Path) -> Path | None:
        """The real path of the git root holding `folder`, or None outside git or when git fails."""
        if folder not in self._roots:
            top = self._run(folder, "rev-parse", "--show-toplevel", timeout_s=GIT_TIMEOUT_S) or None
            self._roots[folder] = Path(os.path.realpath(top)) if top else None
        return self._roots[folder]

    def repo_id(self, root: Path) -> str | None:
        if root not in self._repo_ids:
            self._repo_ids[root] = repo_id(root, ssh_hostname=self._resolve_host, run=self._run)
        return self._repo_ids[root]

    def commits(self, root: Path, tokens: Sequence[str]) -> list[str]:
        """Full SHAs of the tokens `root` resolves to exactly one commit, in token order.

        One `git cat-file --batch-check` per call answers every token not asked before.
        """
        known = self._commits.setdefault(root, {})
        unknown = [token for token in tokens if token not in known]
        if unknown:
            known.update(self._look_up(root, unknown))
        shas: list[str] = []
        for token in tokens:
            sha = known.get(token)
            if sha is not None and sha not in shas:
                shas.append(sha)
        return shas

    def _look_up(self, root: Path, tokens: list[str]) -> dict[str, str | None]:
        answers: dict[str, str | None] = dict.fromkeys(tokens)
        query = "".join(f"{token}^{{commit}}\n" for token in tokens)
        output = self._run(root, "cat-file", "--batch-check", timeout_s=GIT_TIMEOUT_S, stdin=query)
        if output is None:
            return answers
        lines = output.splitlines()
        if len(lines) != len(tokens):
            return answers
        for token, line in zip(tokens, lines, strict=True):
            fields = line.split()
            if len(fields) == 3 and fields[1] == "commit" and _FULL_SHA.fullmatch(fields[0]):
                sha = fields[0]
                # A ref named like the token resolves too; only an object whose name starts with it counts.
                answers[token] = sha if sha.startswith(token) else None
        return answers

    def _resolve_host(self, host: str) -> str | None:
        if host not in self._hosts:
            self._hosts[host] = self._ssh_hostname(host)
        return self._hosts[host]


def exchange_anchors(files: Sequence[str], text: str, cwd: str | None, git: GitProbe) -> FactAnchors:
    """File and commit anchors of one exchange (spec D3, D6)."""
    file_anchors: list[tuple[str, str]] = []
    roots: list[tuple[Path, str]] = []
    for entry in files:
        if len(file_anchors) == MAX_FILE_ANCHORS:
            break
        found = _file_anchor(entry, git)
        if found is None:
            continue
        root, repo, path = found
        if (repo, path) not in file_anchors:
            file_anchors.append((repo, path))
        if all(root != seen for seen, _ in roots):
            roots.append((root, repo))

    cwd_root = _cwd_root(cwd, git)
    if cwd_root is not None and all(cwd_root[0] != seen for seen, _ in roots):
        roots.append(cwd_root)

    commit_anchors: list[tuple[str, str]] = []
    tokens = commit_candidates(text)
    if tokens:
        for root, repo in roots:
            for sha in git.commits(root, tokens):
                if (repo, sha) not in commit_anchors:
                    commit_anchors.append((repo, sha))
            if len(commit_anchors) >= MAX_COMMIT_ANCHORS:
                break
    return FactAnchors(files=tuple(file_anchors), commits=tuple(commit_anchors[:MAX_COMMIT_ANCHORS]))


def _file_anchor(entry: str, git: GitProbe) -> tuple[Path, str, str] | None:
    given = Path(entry)
    if not given.is_absolute() or not given.is_file():
        return None
    root = git.git_root(given.parent)
    if root is None:
        return None
    repo = git.repo_id(root)
    if repo is None:
        return None
    real = Path(os.path.realpath(given))
    if not real.is_relative_to(root):
        return None
    path = real.relative_to(root).as_posix()
    if not valid_anchor_path(path):
        return None
    return root, repo, path


def _cwd_root(cwd: str | None, git: GitProbe) -> tuple[Path, str] | None:
    if not cwd:
        return None
    folder = Path(cwd)
    if not folder.is_absolute() or not folder.is_dir():
        return None
    root = git.git_root(folder)
    if root is None:
        return None
    repo = git.repo_id(root)
    return (root, repo) if repo is not None else None


__all__ = [
    "GIT_TIMEOUT_S",
    "MAX_COMMIT_ANCHORS",
    "MAX_FILE_ANCHORS",
    "FactAnchors",
    "GitProbe",
    "GitRunner",
    "SshHostname",
    "commit_candidates",
    "exchange_anchors",
    "parse_ssh_hostname",
    "repo_id",
    "ssh_config_hostname",
    "valid_anchor_path",
    "valid_repo_id",
]
