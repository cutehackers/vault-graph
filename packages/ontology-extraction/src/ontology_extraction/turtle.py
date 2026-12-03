"""Write a merged ontology as OWL/RDFS in Turtle, and read RDF files back for the viewer
(requires the `rdf` extra: rdflib).

A result of the concepts pipeline is written as classes and object properties. A result of the
typed pipeline (its relationships carry a factuality) is written as individuals: each entity
is an instance of its kind, each asserted relationship is one triple, and every relationship
is also an `rdf:Statement` with its factuality, its decision, and its quotes (one `evidence`
node per quote, with where it came from). A relationship that is not asserted has no plain
triple, so a reader of the graph does not take it for a fact.
"""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

from .models import Decision, Evidence, MergedEntity, MergedOntology, MergedRelationship
from .typed import is_typed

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

    if is_typed(onto):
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
        g.add((node, ns.decision, Literal(ent.decision)))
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
        if rel.factuality:
            g.add((statement, ns.factuality, Literal(rel.factuality)))
        g.add((statement, ns.decision, Literal(rel.decision)))
        for ev in rel.evidence:
            # One node per quote, so each keeps the place it came from.
            quoted = BNode()
            g.add((statement, ns.evidence, quoted))
            g.add((quoted, ns.quote, Literal(ev.quote)))
            g.add((quoted, DCTERMS.source, Literal(f"{ev.document}#{ev.chunk}")))
            g.add((quoted, ns.verified, Literal(ev.verified)))
    return str(g.serialize(format="turtle"))


# --- Reading ---------------------------------------------------------------------------------


def _local(iri: Any) -> str:
    return re.split(r"[#/]", str(iri).rstrip("#/"))[-1]


def _quote(quote: str, source: str, verified: bool) -> Evidence:
    document, _, chunk = source.rpartition("#")
    return Evidence(
        document=document or source,
        chunk=int(chunk) if chunk.isdigit() else 0,
        quote=quote,
        verified=verified,
    )


def _said(g: Any, node: Any) -> dict[str, list[Any]]:
    """What a node says, by the local name of each property."""
    said: dict[str, list[Any]] = {}
    for predicate, value in g.predicate_objects(node):
        said.setdefault(_local(predicate), []).append(value)
    return said


def _evidence(g: Any, said: dict[str, list[Any]]) -> list[Evidence]:
    """The quotes of a statement. Each sits on an `evidence` node with its own source. A file
    that lists quotes and sources on the statement itself does not say which goes with which:
    the source is then given only when there is exactly one."""
    evidence = []
    for node in said.get("evidence", []):
        own = _said(g, node)
        for quote in own.get("quote", []):
            source = str(next(iter(own.get("source", [])), ""))
            verified = str(next(iter(own.get("verified", [])), "true")).lower() == "true"
            evidence.append(_quote(str(quote), source, verified))
    sources = said.get("source", [])
    only = str(sources[0]) if len(sources) == 1 else ""
    evidence += [_quote(str(quote), only, True) for quote in said.get("quote", [])]
    return sorted(evidence, key=lambda ev: (ev.document, ev.chunk, ev.quote))


def _decision(values: list[Any]) -> Decision:
    """A decision as the file gives it: accepted when it gives none. A word this package does
    not use means "review"."""
    if not values:
        return "accepted"
    return "accepted" if str(values[0]) == "accepted" else "review"


def read_rdf(path: Path) -> MergedOntology:
    """Read a Turtle file (or RDF/XML, N-Triples, JSON-LD, by file extension) for the viewer.

    A file this module wrote comes back with its entities, kinds, relationships, factuality,
    decisions and quotes. Any other RDF file is read by these rules:

    - a triple between two IRIs is a relationship, named by the property's label or local name;
    - an object property with a domain and a range is a relationship between those classes;
    - a class or individual is an entity, named by its `rdfs:label` or local name, unless the
      file uses it only as the type of other things: then it is the kind of those things;
    - a thing whose class is an entity too is linked to that class by a `type` relationship.

    Literal values and blank nodes are not shown. `rdf:Statement` nodes are read as
    relationships with whatever factuality, decision and quotes they carry.
    """
    try:
        from rdflib import OWL, RDF, RDFS, Graph, URIRef
        from rdflib.namespace import SKOS
        from rdflib.util import guess_format
    except ImportError as e:  # pragma: no cover - depends on the environment
        raise RuntimeError("reading RDF needs rdflib: pip install 'nolemy-ontology-extraction[rdf]'") from e

    g: Any = Graph()
    try:
        g.parse(str(path), format=guess_format(str(path)) or "turtle")
    except OSError:
        raise  # a missing or unreadable file is reported as that, not as bad RDF
    except Exception as e:  # each rdflib parser raises its own kind of error
        reason = str(e).strip().splitlines()[0] if str(e).strip() else type(e).__name__
        raise ValueError(f"{path} is not a readable RDF file: {reason}") from e
    vocabulary = (str(RDF), str(RDFS), str(OWL))
    domain_of = [RDFS.domain, URIRef("https://schema.org/domainIncludes"), URIRef("http://schema.org/domainIncludes")]
    range_of = [RDFS.range, URIRef("https://schema.org/rangeIncludes"), URIRef("http://schema.org/rangeIncludes")]
    alternate = [URIRef("https://schema.org/alternateName"), URIRef("http://schema.org/alternateName"), SKOS.altLabel]
    property_types = (OWL.ObjectProperty, OWL.DatatypeProperty, OWL.AnnotationProperty, RDF.Property)
    properties = {s for t in property_types for s in g.subjects(RDF.type, t)}

    def is_thing(node: Any) -> bool:
        return isinstance(node, URIRef) and node not in properties and not str(node).startswith(vocabulary)

    def label(node: Any) -> str:
        return str(g.value(node, RDFS.label) or _local(node))

    # Relationships: (source, property, target, factuality) -> what the file says about it.
    # The same three may stand twice with different factuality: asserted here, negated there.
    Line = tuple[Any, Any, Any, str | None]
    lines: dict[Line, dict[str, Any]] = {}
    for statement in g.subjects(RDF.type, RDF.Statement):
        s, p, o = (g.value(statement, part) for part in (RDF.subject, RDF.predicate, RDF.object))
        if not (is_thing(s) and isinstance(p, URIRef) and is_thing(o)):
            continue  # a statement about a value, or one with a part missing
        said = _said(g, statement)
        factuality = str(said["factuality"][0]) if said.get("factuality") else None
        lines[(s, p, o, factuality)] = {
            "decision": _decision(said.get("decision", [])),
            "evidence": _evidence(g, said),
        }
    stated = {key[:3] for key in lines}
    for s, p, o in g:
        plain = is_thing(s) and is_thing(o) and (p == RDFS.subClassOf or not str(p).startswith(vocabulary))
        if plain and p not in alternate and (s, p, o) not in stated:
            lines[(s, p, o, None)] = {"decision": "accepted"}
    crossed: set[Line] = set()  # lines the file does not state: every domain with every range
    for p in g.subjects(RDF.type, OWL.ObjectProperty):
        domains = [d for name in domain_of for d in g.objects(p, name) if is_thing(d)]
        ranges = [r for name in range_of for r in g.objects(p, name) if is_thing(r)]
        # With several domains or ranges the file does not say which go together.
        decision = "accepted" if len(domains) == len(ranges) == 1 else "review"
        for d in domains:
            for r in ranges:
                key = (d, p, r, None)
                if (d, p, r) not in stated and key not in lines:
                    lines[key] = {"decision": decision}
                    if decision == "review":
                        crossed.add(key)
    # A class that is an entity in its own right is also linked to its instances.
    related = {end for s, _, o, _ in lines for end in (s, o)}
    for s, o in g.subject_objects(RDF.type):
        if is_thing(s) and o in related:
            lines[(s, RDF.type, o, None)] = {"decision": "accepted"}

    # Entities: the ends of relationships, and declared things that are not just a kind.
    ends = {end for s, _, o, _ in lines for end in (s, o)}
    declared = {
        s for t in (OWL.Class, RDFS.Class, OWL.NamedIndividual) for s in g.subjects(RDF.type, t) if is_thing(s)
    }
    only_kinds = set(g.objects(None, RDF.type)) - ends
    names: dict[Any, str] = {}
    taken: set[str] = set()
    entities = []
    for node in sorted(ends | (declared - only_kinds), key=str):
        # Two things with one label are told apart by their local name, then by their IRI.
        own = label(node)
        choices = (own, f"{own} ({_local(node)})", str(node))
        name = names[node] = next(choice for choice in choices if choice not in taken)
        taken.add(name)
        kinds = [t for t in g.objects(node, RDF.type) if is_thing(t)]
        entities.append(
            MergedEntity(
                name=name,
                aliases=sorted({str(a) for p in alternate for a in g.objects(node, p)}),
                description=str(g.value(node, RDFS.comment) or ""),
                kind=label(min(kinds, key=str)) if kinds else None,
                decision=_decision(_said(g, node).get("decision", [])),
            )
        )
    relationships = [
        MergedRelationship(source=names[s], predicate=label(p), target=names[o], factuality=factuality, **said)
        for (s, p, o, factuality), said in sorted(lines.items(), key=lambda item: [str(part) for part in item[0]])
        if s != o
    ]
    ambiguous = sum(s != o for s, _, o, _ in crossed)
    warnings = (
        [f"{ambiguous} relationships pair every domain of a property with every range of it"]
        if ambiguous else []
    )
    return MergedOntology(entities=entities, relationships=relationships, warnings=warnings)
