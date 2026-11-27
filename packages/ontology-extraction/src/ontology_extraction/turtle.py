"""Export a merged ontology as OWL/RDFS in Turtle (requires the `rdf` extra: rdflib)."""

from __future__ import annotations

import re
from typing import Any

from .models import MergedOntology

_NON_WORD = re.compile(r"[^\w]+")

_XSD_NAMES = {
    "string": "string",
    "integer": "integer",
    "decimal": "decimal",
    "boolean": "boolean",
    "date": "date",
    "datetime": "dateTime",
}


def local_name(text: str) -> str:
    """IRI-safe local name. `\\w` is Unicode-aware, so Korean names stay readable."""
    name = _NON_WORD.sub("_", text.strip()).strip("_") or "unnamed"
    return f"_{name}" if name[0].isdigit() else name


def to_turtle(onto: MergedOntology, namespace: str) -> str:
    try:
        from rdflib import OWL, RDF, RDFS, XSD, Graph, Literal, Namespace
        from rdflib.namespace import DCTERMS
    except ImportError as e:  # pragma: no cover - depends on the environment
        raise RuntimeError("Turtle export needs rdflib: pip install 'nolemy-ontology-extraction[rdf]'") from e

    ns = Namespace(namespace)
    sdo = Namespace("https://schema.org/")
    g: Any = Graph()
    g.bind("onto", ns)
    g.bind("owl", OWL)
    g.bind("schema", sdo)
    g.bind("dcterms", DCTERMS)

    def sources(evidence: list[Any]) -> list[str]:
        return sorted({f"{ev.document}#{ev.chunk}" for ev in evidence})

    classes: dict[str, Any] = {}
    for ent in onto.entities:
        cls = ns[local_name(ent.name)]
        classes[ent.name] = cls
        g.add((cls, RDF.type, OWL.Class))
        g.add((cls, RDFS.label, Literal(ent.name)))
        for alias in ent.aliases:
            g.add((cls, sdo.alternateName, Literal(alias)))
        if ent.description:
            g.add((cls, RDFS.comment, Literal(ent.description)))
        for src in sources(ent.evidence):
            g.add((cls, DCTERMS.source, Literal(src)))
        for prop in ent.properties:
            p = ns[f"{local_name(ent.name)}_{local_name(prop.name)}"]
            g.add((p, RDF.type, OWL.DatatypeProperty))
            g.add((p, RDFS.label, Literal(prop.name)))
            g.add((p, RDFS.domain, cls))
            g.add((p, RDFS.range, XSD[_XSD_NAMES[prop.datatype]]))

    for rel in onto.relationships:
        p = ns[local_name(rel.predicate)]
        g.add((p, RDF.type, OWL.ObjectProperty))
        g.add((p, RDFS.label, Literal(rel.predicate)))
        # The same predicate may link several class pairs, so schema:*Includes, not rdfs:domain.
        g.add((p, sdo.domainIncludes, classes[rel.source]))
        g.add((p, sdo.rangeIncludes, classes[rel.target]))
        for src in sources(rel.evidence):
            g.add((p, DCTERMS.source, Literal(src)))

    return str(g.serialize(format="turtle"))
