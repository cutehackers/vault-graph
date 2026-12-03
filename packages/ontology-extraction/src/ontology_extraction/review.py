"""Correct an extraction in the browser: the viewer with editing on, served from this machine.

`ontology-extract review OUT` opens the page. Every correction the person makes is added to
the corrections file at once, applied again to what the main model extracted, and written back
to `OUT/ontology.json`. A session that corrected something leaves one line in
`OUT/history.jsonl`, kept up to date after every correction, so it is there however the
session ends.

The server listens on 127.0.0.1 only. A request that changes anything must carry the token
that is written into the page, so another site open in the same browser cannot post to it.
The page itself is given to anything on this machine that asks, token included: the token
keeps other sites out, not other programs of the same user.
"""

from __future__ import annotations

import json
import secrets
import sys
import threading
import webbrowser
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from pydantic import ValidationError

from . import corrections as fixes
from . import record
from .models import MergedOntology
from .typed import FACTUALITY, KINDS, NOT_IN_LIST, RELATIONS, is_typed
from .viewer import to_html

LOCAL_HOSTS = ("127.0.0.1", "localhost")
MAX_BODY = 1_000_000  # bytes of one request; a correction is a few hundred


class Refused(Exception):
    """A request that is well formed but cannot be done as things stand."""


def _main_model(out: Path) -> str:
    """The model whose output the person looks at: the one `report.json` names."""
    try:
        model = json.loads((out / "report.json").read_text(encoding="utf-8"))["model"]
    except (OSError, ValueError, KeyError):
        return "model"
    return record.slug(str(model))


class Session:
    """One output folder being corrected."""

    def __init__(self, out: Path, corrections_path: Path, namespace: str) -> None:
        self.out = out
        self.corrections_path = corrections_path
        self.namespace = namespace
        self.title = out.resolve().name
        self.token = secrets.token_urlsafe(16)
        self.id = secrets.token_hex(4)  # marks this session's line in the history
        self.lock = threading.Lock()
        self.extracted = self._extracted()

    def _extracted(self) -> MergedOntology:
        """What the main model extracted. A folder from before corrections existed has only
        `ontology.json`, which is then taken as the extraction and saved as such."""
        outputs = record.load_extracted(self.out)
        main = _main_model(self.out)
        if main in outputs:
            return outputs[main]
        onto = MergedOntology.model_validate_json(
            (self.out / "ontology.json").read_text(encoding="utf-8")
        )
        record.save_extracted(self.out, main, onto)
        return onto

    def _corrected(self) -> tuple[MergedOntology, dict[str, Any]]:
        """The ontology with the corrections applied, and what the page needs besides it:
        the corrections made and what the editing controls offer."""
        made = fixes.load(self.corrections_path)
        onto, outcomes = fixes.apply(self.extracted, made)
        typed = is_typed(onto)
        extra = {
            "corrections": [
                {**c.model_dump(exclude_none=True), "outcome": outcomes[c.id]} for c in made
            ],
            "edit": {
                "token": self.token,
                "kinds": KINDS if typed else None,
                "relations": {**RELATIONS, NOT_IN_LIST: ""} if typed else None,
                "factualities": list(FACTUALITY) if typed else None,
            },
        }
        return onto, extra

    def page(self) -> str:
        with self.lock:
            onto, extra = self._corrected()
        return to_html(onto, self.title, extra)

    def add(self, payload: dict[str, Any]) -> dict[str, Any]:
        correction = fixes.Correction.model_validate(payload)
        if is_typed(self.extracted):
            _check_typed(correction)
        with self.lock:
            fixes.append(self.corrections_path, correction)
            return self._saved()

    def undo(self, correction_id: str) -> dict[str, Any]:
        """Take a correction back, unless later corrections only make sense with it."""
        with self.lock:
            made = fixes.load(self.corrections_path)
            if fixes.needed_by(self.extracted, made, correction_id):
                raise Refused("later corrections depend on this one")
            fixes.remove(self.corrections_path, correction_id)
            return self._saved()

    def _saved(self) -> dict[str, Any]:
        """Write the corrected ontology over the files that are already there and bring this
        session's line in the history up to date. Returns what the page shows from now on."""
        onto, extra = self._corrected()
        formats = {f for f in ("ttl", "html") if (self.out / f"ontology.{f}").exists()}
        record.write_ontology(self.out, onto, formats, self.namespace, self.title)
        try:
            self._record()
        except (OSError, ValueError, KeyError) as e:
            # The correction is saved. Only the history line is missing.
            print(f"history not updated: {e}", file=sys.stderr)
        return {"title": self.title, **onto.model_dump(), **extra}

    def _record(self) -> None:
        made = fixes.load(self.corrections_path)
        outputs = record.load_extracted(self.out)
        main = _main_model(self.out)
        ordered = {main: outputs.pop(main), **outputs}
        row = record.run_row("review", ordered, made) | {"session": self.id}
        record.put_session_row(self.out, row)


def _check_typed(correction: fixes.Correction) -> None:
    """A relationship a person writes into a typed ontology uses its lists, like the rest."""
    written = correction.to if correction.action == "change_relation" else correction.relation
    if written is None or correction.action not in ("change_relation", "add_relation"):
        return
    if written.predicate not in RELATIONS and written.predicate != NOT_IN_LIST:
        raise ValueError(f"unknown relation: {written.predicate}")
    if written.factuality not in FACTUALITY:
        raise ValueError(f"unknown factuality: {written.factuality}")


def _handler(session: Session) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            pass  # keep the terminal quiet

        def _send(self, status: HTTPStatus, body: str, content_type: str) -> None:
            raw = body.encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", f"{content_type}; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(raw)

        def _json(self, data: Any, status: HTTPStatus = HTTPStatus.OK) -> None:
            self._send(status, json.dumps(data, ensure_ascii=False), "application/json")

        def _local(self) -> bool:
            host = (self.headers.get("Host") or "").rsplit(":", 1)[0]
            return host in LOCAL_HOSTS

        def _may_write(self) -> bool:
            token = self.headers.get("X-Token") or ""
            # Bytes: compare_digest refuses text that is not ASCII.
            if self._local() and secrets.compare_digest(token.encode(), session.token.encode()):
                return True
            self._json({"error": "not allowed"}, HTTPStatus.FORBIDDEN)
            return False

        def do_GET(self) -> None:
            if not self._local():
                self._json({"error": "not allowed"}, HTTPStatus.FORBIDDEN)
            elif self.path == "/":
                self._send(HTTPStatus.OK, session.page(), "text/html")
            else:
                self._json({"error": "not found"}, HTTPStatus.NOT_FOUND)

        def do_POST(self) -> None:
            if not self._may_write():
                return
            if self.path != "/corrections":
                self._json({"error": "not found"}, HTTPStatus.NOT_FOUND)
                return
            try:
                length = int(self.headers.get("Content-Length") or 0)
                if not 0 < length <= MAX_BODY:
                    raise ValueError("a correction is expected in the body")
                payload = json.loads(self.rfile.read(length).decode("utf-8"))
                self._json(session.add(payload))
            except (ValueError, ValidationError) as e:
                self._json({"error": str(e)}, HTTPStatus.BAD_REQUEST)

        def do_DELETE(self) -> None:
            if not self._may_write():
                return
            prefix = "/corrections/"
            if not self.path.startswith(prefix):
                self._json({"error": "not found"}, HTTPStatus.NOT_FOUND)
                return
            try:
                self._json(session.undo(self.path[len(prefix):]))
            except Refused as e:
                self._json({"error": str(e), "refused": True}, HTTPStatus.CONFLICT)
            except ValueError as e:
                self._json({"error": str(e)}, HTTPStatus.BAD_REQUEST)

    return Handler


def make_server(session: Session, port: int) -> ThreadingHTTPServer:
    return ThreadingHTTPServer(("127.0.0.1", port), _handler(session))


def serve(session: Session, port: int, open_browser: bool) -> None:
    """Serve the page until the person stops it with Ctrl-C."""
    server = make_server(session, port)
    url = f"http://127.0.0.1:{server.server_address[1]}/"
    print(f"{url}  (Ctrl-C to stop)", flush=True)
    if open_browser:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
