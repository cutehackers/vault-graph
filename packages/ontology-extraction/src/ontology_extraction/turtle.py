"""Export a merged ontology as OWL/RDFS in Turtle (requires the `rdf` extra: rdflib).

A result of the concepts pipeline is written as classes and object properties. A result of the
typed pipeline (its relationships carry a factuality) is written as individuals: each entity
is an instance of its kind, each asserted relationship is one triple, and every relationship
is also an `rdf:Statement` with its factuality, its decision, and its quotes. A relationship
that is not asserted has no plain triple, so a reader of the graph does not take it for a fact.
"""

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

    if any(rel.factuality for rel in onto.relationships):
        return _typed_turtle(onto, g, ns, sources)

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


def _typed_turtle(onto: MergedOntology, g: Any, ns: Any, sources: Any) -> str:
    from rdflib import OWL, RDF, RDFS, BNode, Literal
    from rdflib.namespace import DCTERMS, SDO

    nodes: dict[str, Any] = {}
    for ent in onto.entities:
        node = nodes[ent.name] = ns[local_name(ent.name)]
        g.add((node, RDF.type, OWL.NamedIndividual))
        if ent.kind:
            kind = ns[f"Kind_{local_name(ent.kind)}"]
            g.add((kind, RDF.type, OWL.Class))
            g.add((kind, RDFS.label, Literal(ent.kind)))
            g.add((node, RDF.type, kind))
        g.add((node, RDFS.label, Literal(ent.name)))
        for alias in ent.aliases:
            g.add((node, SDO.alternateName, Literal(alias)))
        for src in sources(ent.evidence):
            g.add((node, DCTERMS.source, Literal(src)))
    for rel in onto.relationships:
        p = ns[local_name(rel.predicate)]
        g.add((p, RDF.type, OWL.ObjectProperty))
        g.add((p, RDFS.label, Literal(rel.predicate)))
        if rel.factuality == "asserted":
            g.add((nodes[rel.source], p, nodes[rel.target]))
        statement = BNode()
        g.add((statement, RDF.type, RDF.Statement))
        g.add((statement, RDF.subject, nodes[rel.source]))
        g.add((statement, RDF.predicate, p))
        g.add((statement, RDF.object, nodes[rel.target]))
        g.add((statement, ns.factuality, Literal(rel.factuality)))
        g.add((statement, ns.decision, Literal(rel.decision)))
        for ev in rel.evidence:
            g.add((statement, ns.quote, Literal(ev.quote)))
        for src in sources(rel.evidence):
            g.add((statement, DCTERMS.source, Literal(src)))
    return str(g.serialize(format="turtle"))
