"""Write a merged ontology as one HTML file a person can open in a browser.

The file holds the page, its styles and scripts, and the ontology as JSON. It loads nothing
from the network. The page shows the graph, lists what looks wrong (entities no relationship
touches, groups cut off from the rest, relationships that failed a check, negated or
conflicting relationships), and shows the quotes behind every entity and relationship.

The page is kept as separate files next to this one and joined here:

- page.html   the layout, with __TITLE__, __STYLE__, __DATA__ and __SCRIPT__ to fill in
- style.css   colours and layout; both themes
- model.js    nodes, edges, the list of things to check, and the filter state
- graph.js    layout, camera, drawing, and pointer handling of the graph
- panels.js   detail panel, sidebar, tables, and search
- edit.js     the controls for correcting, used when `review.py` serves the page
- app.js      header, theme, keyboard shortcuts, and start-up
"""

from __future__ import annotations

import html
import json
from importlib import resources
from typing import Any

from ..models import MergedOntology

# Later scripts use what earlier ones define.
SCRIPTS = ("model.js", "graph.js", "panels.js", "edit.js", "app.js")


def _read(name: str) -> str:
    return resources.files(__package__).joinpath(name).read_text(encoding="utf-8")


def to_html(
    onto: MergedOntology, title: str = "ontology", extra: dict[str, Any] | None = None
) -> str:
    """The page for one ontology. `extra` adds to what the page is given: `review.py` uses it
    to turn editing on."""
    data = {"title": title, **onto.model_dump(), **(extra or {})}
    # No "<" in the JSON: "</script" would end the element that carries it, and "<!--" with
    # "<script" would keep the real end tag from closing it.
    payload = json.dumps(data, ensure_ascii=False).replace("<", "\\u003c")
    # The data goes in last, so nothing inside it is taken for a marker.
    return (
        _read("page.html")
        .replace("__TITLE__", html.escape(title))
        .replace("__STYLE__", _read("style.css"))
        .replace("__SCRIPT__", "\n".join(_read(name) for name in SCRIPTS))
        .replace("__DATA__", payload)
    )
