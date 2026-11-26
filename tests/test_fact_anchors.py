"""Deterministic file and commit anchors for `vault-session-facts-input/2` (spec 2026-11-26 v2 input 2, A2-A5, A10).

Every test builds real temporary git repositories. The SSH host alias resolver is always injected, so the tests
never read the real SSH config.
"""

from __future__ import annotations

import hashlib
import re
import subprocess
import unicodedata
from pathlib import Path

import pytest

from vault_graph.interface.composition.adapters.fact_anchors import (
    FactAnchors,
    GitProbe,
    commit_candidates,
    exchange_anchors,
    parse_ssh_hostname,
    repo_id,
)
from vault_graph.operation.scope.git_command import run_git

_SEGMENT = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")


def contract_repo_ok(value: str) -> bool:
    """Contract §2 repository id format, written here independently of the module."""
    return 1 <= len(value) <= 128 and all(_SEGMENT.fullmatch(part) for part in value.split("/"))


def contract_path_ok(value: str) -> bool:
    """Contract §2 relative path rules, written here independently of the module."""
    if not 1 <= len(value) <= 300 or value != value.strip():
        return False
    if value.startswith(("/", "~")) or re.match(r"[A-Za-z]:", value):
        return False
    if "\\" in value or "," in value or any(unicodedata.category(ch) in {"Cc", "Zl", "Zp"} for ch in value):
        return False
    return all(part not in {"", ".", ".."} for part in value.split("/"))


def no_ssh(host: str) -> str | None:
    return None


def git(folder: Path, *arguments: str) -> str:
    result = subprocess.run(
        ("git", "-C", str(folder), "-c", "user.name=t", "-c", "user.email=t@example.com", *arguments),
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout.strip()


def make_repo(folder: Path, origin: str | None = None) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    git(folder, "init", "-q")
    if origin is not None:
        git(folder, "remote", "add", "origin", origin)
    return folder.resolve()


def commit(folder: Path, message: str) -> str:
    git(folder, "commit", "-q", "--allow-empty", "-m", message)
    return git(folder, "rev-parse", "HEAD")


def write(path: Path, text: str = "x\n") -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


class CountingRunner:
    def __init__(self) -> None:
        self.calls: list[tuple[Path, tuple[str, ...], float | None]] = []

    def __call__(
        self, folder: Path, *arguments: str, timeout_s: float | None = None, stdin: str | None = None
    ) -> str | None:
        self.calls.append((folder, arguments, timeout_s))
        return run_git(folder, *arguments, timeout_s=timeout_s, stdin=stdin)

    def count(self, *prefix: str) -> int:
        return sum(1 for _, arguments, _ in self.calls if arguments[: len(prefix)] == prefix)


# run_git standard input


def test_run_git_passes_standard_input(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "r")
    sha = commit(repo, "one")

    out = run_git(repo, "cat-file", "--batch-check", stdin=f"{sha[:7]}^{{commit}}\nzz^{{commit}}\n")

    assert out is not None
    lines = out.splitlines()
    assert lines[0].startswith(f"{sha} commit ")
    assert lines[1] == "zz^{commit} missing"


# A2: files that cannot be used drop out alone, the rest keep contract form


def test_unusable_files_drop_out_and_the_first_32_pairs_stay_in_order(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "app", "https://github.com/me/app.git")
    outside = write(tmp_path / "plain" / "notes.md")
    outside_target = write(tmp_path / "plain" / "target.py")
    link = repo / "link.py"
    link.symlink_to(outside_target)
    comma = write(repo / "a,b.py")
    long_name = write(repo / ("d" * 120) / ("e" * 120) / ("f" * 70 + ".py"))
    first = write(repo / "src" / "first.py")
    gone_worktree = repo / ".worktrees" / "gone" / "src" / "first.py"
    many = [write(repo / "pkg" / f"m{index:02d}.py") for index in range(40)]

    files = [
        str(repo / "missing.py"),
        str(gone_worktree),
        str(outside),
        str(comma),
        str(link),
        str(long_name),
        "relative/path.py",
        str(first),
        str(first),
        *(str(path) for path in many),
    ]
    anchors = exchange_anchors(files, "", None, GitProbe(ssh_hostname=no_ssh))

    expected = [("github.com/me/app", "src/first.py")] + [
        ("github.com/me/app", f"pkg/m{index:02d}.py") for index in range(31)
    ]
    assert list(anchors.files) == expected
    assert anchors.commits == ()
    for repo_value, path_value in anchors.files:
        assert contract_repo_ok(repo_value)
        assert contract_path_ok(path_value)


def test_a_symlinked_folder_inside_the_repo_yields_the_real_path(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "app", "git@github.com:me/app.git")
    real = write(repo / "real" / "x.py")
    (repo / "alias").symlink_to(repo / "real")

    anchors = exchange_anchors([str(repo / "alias" / "x.py"), str(real)], "", None, GitProbe(ssh_hostname=no_ssh))

    assert anchors.files == (("github.com/me/app", "real/x.py"),)


# A3: repository id is the same for every remote form; folder name without a remote


@pytest.mark.parametrize(
    "origin",
    [
        "git@github.com:me/app.git",
        "https://github.com/me/app",
        "ssh://git@github.com/me/app.git",
        "HTTPS://GitHub.com/Me/App.GIT",
    ],
)
def test_repo_id_is_the_same_for_every_remote_form(tmp_path: Path, origin: str) -> None:
    repo = make_repo(tmp_path / "x", origin)

    assert repo_id(repo, ssh_hostname=no_ssh) == "github.com/me/app"


def test_repo_id_falls_back_to_the_folder_name(tmp_path: Path) -> None:
    bare = make_repo(tmp_path / "no-remote")
    local = make_repo(tmp_path / "local_remote", str(tmp_path / "no-remote"))
    file_url = make_repo(tmp_path / "file.remote", f"file://{tmp_path / 'no-remote'}")
    odd = make_repo(tmp_path / "odd", "https://github.com/me/bad name")

    assert repo_id(bare, ssh_hostname=no_ssh) == "no-remote"
    assert repo_id(local, ssh_hostname=no_ssh) == "local_remote"
    assert repo_id(file_url, ssh_hostname=no_ssh) == "file.remote"
    assert repo_id(odd, ssh_hostname=no_ssh) == "odd"


def test_a_repo_whose_folder_name_breaks_the_format_gets_no_anchors(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "my app")
    sha = commit(repo, "one")
    path = write(repo / "a.py")

    assert repo_id(repo, ssh_hostname=no_ssh) is None
    anchors = exchange_anchors([str(path)], f"see {sha}", str(repo), GitProbe(ssh_hostname=no_ssh))

    assert anchors == FactAnchors(files=(), commits=())


def test_a_worktree_and_its_main_repo_get_the_same_id(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "main", "git@github.com:me/app.git")
    commit(repo, "one")
    worktree = tmp_path / "wt"
    git(repo, "worktree", "add", "-q", str(worktree))
    in_main = write(repo / "a.py")
    in_worktree = write(worktree / "b.py")

    anchors = exchange_anchors([str(in_main), str(in_worktree)], "", None, GitProbe(ssh_hostname=no_ssh))

    assert anchors.files == (("github.com/me/app", "a.py"), ("github.com/me/app", "b.py"))


# A4: SSH host aliases resolve through the injected resolver


def test_ssh_host_alias_resolves_and_falls_back_to_the_written_host(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "vg", "git@me.github.com:cutehackers/vault-graph.git")
    asked: list[str] = []

    def alias(host: str) -> str | None:
        asked.append(host)
        return "github.com" if host == "me.github.com" else None

    assert repo_id(repo, ssh_hostname=alias) == "github.com/cutehackers/vault-graph"
    assert repo_id(repo, ssh_hostname=no_ssh) == "me.github.com/cutehackers/vault-graph"
    assert asked == ["me.github.com"]


def test_ssh_url_remotes_resolve_and_https_remotes_never_ask(tmp_path: Path) -> None:
    ssh_url = make_repo(tmp_path / "s", "ssh://git@me.github.com:22/cutehackers/vault-graph.git")
    https = make_repo(tmp_path / "h", "https://me.github.com/cutehackers/vault-graph.git")
    asked: list[str] = []

    def alias(host: str) -> str | None:
        asked.append(host)
        return "github.com"

    assert repo_id(ssh_url, ssh_hostname=alias) == "github.com/cutehackers/vault-graph"
    assert asked == ["me.github.com"]
    assert repo_id(https, ssh_hostname=alias) == "me.github.com/cutehackers/vault-graph"
    assert asked == ["me.github.com"]


def test_git_probe_asks_each_ssh_host_once(tmp_path: Path) -> None:
    one = make_repo(tmp_path / "one", "git@me.github.com:me/one.git")
    two = make_repo(tmp_path / "two", "git@me.github.com:me/two.git")
    asked: list[str] = []

    def alias(host: str) -> str | None:
        asked.append(host)
        return "github.com"

    probe = GitProbe(ssh_hostname=alias)
    anchors = exchange_anchors([str(write(one / "a.py")), str(write(two / "b.py"))], "", None, probe)

    assert anchors.files == (("github.com/me/one", "a.py"), ("github.com/me/two", "b.py"))
    assert asked == ["me.github.com"]


def test_parse_ssh_hostname_reads_the_hostname_line() -> None:
    output = "host me.github.com\nuser git\nhostname github.com\nport 22\nhostkeyalias none\n"

    assert parse_ssh_hostname(output) == "github.com"
    assert parse_ssh_hostname("host x\nport 22\n") is None
    assert parse_ssh_hostname("hostname \n") is None
    assert parse_ssh_hostname("") is None


# A5: only verified commits go out, as full SHAs


def colliding_commits(tree: str) -> tuple[bytes, bytes, str]:
    """Two commit bodies whose SHA-1 share a 7-character prefix that holds a digit and a letter."""
    seen: dict[str, bytes] = {}
    index = 0
    while True:
        body = f"tree {tree}\nauthor t <t@e> 0 +0000\ncommitter t <t@e> 0 +0000\n\nc{index}\n".encode()
        sha = hashlib.sha1(b"commit %d\x00" % len(body) + body).hexdigest()
        prefix = sha[:7]
        other = seen.get(prefix)
        if other is not None and re.search(r"[a-f]", prefix) and re.search(r"[0-9]", prefix):
            return other, body, prefix
        seen.setdefault(prefix, body)
        index += 1


def store_commit(repo: Path, body: bytes) -> str:
    result = subprocess.run(
        ("git", "-C", str(repo), "hash-object", "-t", "commit", "-w", "--stdin"),
        input=body,
        check=True,
        capture_output=True,
    )
    return result.stdout.decode().strip()


def test_commit_candidates_keep_hex_words_in_first_seen_order() -> None:
    uuid = "68d8055e-74d1-4710-94b3-0899260342e1"
    sha256 = "a" * 32 + "1" * 32
    text = (
        f"a53039c then {uuid} and 2026 and deadbeef and ABC1234 and x_abc1234 abc1234x "
        f"`a53039c` {sha256} {'b2' * 25} 1234abc."
    )

    assert commit_candidates(text) == ["a53039c", sha256, "1234abc"]


def test_commit_candidates_stop_at_256() -> None:
    words = " ".join(f"{index:07x}a" for index in range(300))

    assert len(commit_candidates(words)) == 256


def test_only_real_commits_go_out_as_full_shas_file_repo_first(tmp_path: Path) -> None:
    file_repo = make_repo(tmp_path / "files", "https://github.com/me/files")
    cwd_repo = make_repo(tmp_path / "cwd", "https://github.com/me/cwd")
    file_commits = [commit(file_repo, f"f{index}") for index in range(2)]
    cwd_commits = [commit(cwd_repo, f"c{index}") for index in range(2)]
    tree = git(file_repo, "rev-parse", "HEAD^{tree}")
    body_one, body_two, shared = colliding_commits(tree)
    twins = {store_commit(file_repo, body_one), store_commit(file_repo, body_two)}
    assert len(twins) == 2 and all(sha.startswith(shared) for sha in twins)
    # git reports an ambiguous short id under `^{commit}` as missing.
    assert run_git(file_repo, "cat-file", "--batch-check", stdin=f"{shared}^{{commit}}\n") == (
        f"{shared}^{{commit}} missing"
    )
    path = write(file_repo / "a.py")

    text = " ".join(
        [
            cwd_commits[0],
            cwd_commits[1][:7],
            file_commits[0][:7],
            file_commits[1],
            "0123456789abcdef0123456789abcdef01234567",
            "68d8055e-74d1-4710-94b3-0899260342e1",
            "ab" * 32,
            "2026",
            "deadbeef",
            shared,
        ]
    )
    anchors = exchange_anchors([str(path)], text, str(cwd_repo), GitProbe(ssh_hostname=no_ssh))

    assert anchors.commits == (
        ("github.com/me/files", file_commits[0]),
        ("github.com/me/files", file_commits[1]),
        ("github.com/me/cwd", cwd_commits[0]),
        ("github.com/me/cwd", cwd_commits[1]),
    )


def test_a_branch_named_like_a_hex_word_is_not_a_commit(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "r", "https://github.com/me/r")
    commit(repo, "one")
    git(repo, "branch", "cafe1234")

    anchors = exchange_anchors([], "cafe1234", str(repo), GitProbe(ssh_hostname=no_ssh))

    assert anchors.commits == ()


def test_commits_stop_at_16(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "r", "https://github.com/me/r")
    shas = [commit(repo, f"m{index}") for index in range(20)]

    anchors = exchange_anchors([], " ".join(shas), str(repo), GitProbe(ssh_hostname=no_ssh))

    assert anchors.commits == tuple(("github.com/me/r", sha) for sha in shas[:16])


def test_without_cwd_only_the_file_repo_is_checked(tmp_path: Path) -> None:
    file_repo = make_repo(tmp_path / "files", "https://github.com/me/files")
    other = make_repo(tmp_path / "other", "https://github.com/me/other")
    own = commit(file_repo, "own")
    foreign = commit(other, "foreign")
    path = write(file_repo / "a.py")
    text = f"{own} {foreign}"

    for cwd in (None, str(tmp_path / "deleted-worktree")):
        anchors = exchange_anchors([str(path)], text, cwd, GitProbe(ssh_hostname=no_ssh))
        assert anchors.commits == (("github.com/me/files", own),)

    assert exchange_anchors([], text, None, GitProbe(ssh_hostname=no_ssh)) == FactAnchors(files=(), commits=())


def test_a_commit_in_two_repos_of_the_exchange_gets_one_entry_per_repo(tmp_path: Path) -> None:
    origin = make_repo(tmp_path / "upstream")
    sha = commit(origin, "shared")
    clone = tmp_path / "clone"
    subprocess.run(("git", "clone", "-q", str(origin), str(clone)), check=True)
    git(clone, "remote", "set-url", "origin", "https://github.com/me/clone")

    anchors = exchange_anchors([str(write(clone / "a.py"))], sha, str(origin), GitProbe(ssh_hostname=no_ssh))

    assert anchors.commits == (("github.com/me/clone", sha), ("upstream", sha))


# A10: git failure drops anchors only; one root lookup per folder per job


def test_missing_git_gives_empty_anchors_without_raising(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    repo = make_repo(tmp_path / "r", "https://github.com/me/r")
    sha = commit(repo, "one")
    path = write(repo / "a.py")
    monkeypatch.setenv("PATH", str(tmp_path / "empty-bin"))

    anchors = exchange_anchors([str(path)], sha, str(repo), GitProbe(ssh_hostname=no_ssh))

    assert anchors == FactAnchors(files=(), commits=())


def test_a_failing_git_runner_gives_empty_anchors(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "r", "https://github.com/me/r")
    sha = commit(repo, "one")
    path = write(repo / "a.py")
    calls: list[tuple[str, ...]] = []

    def failing(folder: Path, *arguments: str, timeout_s: float | None = None, stdin: str | None = None) -> None:
        calls.append(arguments)
        return None

    anchors = exchange_anchors([str(path)], sha, str(repo), GitProbe(ssh_hostname=no_ssh, run=failing))

    assert anchors == FactAnchors(files=(), commits=())
    assert calls


def test_failing_cat_file_drops_only_commits(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "r", "https://github.com/me/r")
    sha = commit(repo, "one")
    path = write(repo / "a.py")

    def no_cat_file(
        folder: Path, *arguments: str, timeout_s: float | None = None, stdin: str | None = None
    ) -> str | None:
        if arguments[:1] == ("cat-file",):
            return None
        return run_git(folder, *arguments, timeout_s=timeout_s, stdin=stdin)

    anchors = exchange_anchors([str(path)], sha, str(repo), GitProbe(ssh_hostname=no_ssh, run=no_cat_file))

    assert anchors == FactAnchors(files=(("github.com/me/r", "a.py"),), commits=())


def test_git_probe_asks_each_folder_and_root_once_with_a_5_second_limit(tmp_path: Path) -> None:
    repo = make_repo(tmp_path / "r", "https://github.com/me/r")
    sha = commit(repo, "one")
    first = write(repo / "src" / "a.py")
    second = write(repo / "src" / "b.py")
    runner = CountingRunner()
    probe = GitProbe(ssh_hostname=no_ssh, run=runner)

    one = exchange_anchors([str(first), str(second)], sha, str(repo / "src"), probe)
    two = exchange_anchors([str(second)], sha, str(repo / "src"), probe)

    assert one.commits == two.commits == (("github.com/me/r", sha),)
    assert runner.count("rev-parse", "--show-toplevel") == 1
    assert runner.count("config", "--get", "remote.origin.url") == 1
    assert runner.count("cat-file") == 1
    assert {timeout for _, _, timeout in runner.calls} == {5.0}
