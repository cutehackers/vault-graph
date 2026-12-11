use crate::turtle::write_literal;
use crate::vocab::HEADER;
use crate::{IntentId, shorten_hash};

pub const TRACE_SHAPES: &str = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
@prefix vg: <urn:vg:ns:> .\n\
\n\
vg:TraceLinkShape a sh:NodeShape ;\n    \
sh:targetClass vg:TraceLink ;\n    \
sh:property [ sh:path vg:traces ; sh:minCount 1 ; sh:maxCount 1 ; sh:nodeKind sh:IRI ; sh:pattern \"^urn:vg:intent:\" ] ;\n    \
sh:property [ sh:path vg:place ; sh:minCount 1 ; sh:maxCount 1 ; sh:datatype xsd:string ; sh:minLength 1 ] ;\n    \
sh:property [ sh:path vg:inFile ; sh:minCount 1 ; sh:maxCount 1 ; sh:datatype xsd:string ; sh:minLength 1 ] ;\n    \
sh:property [ sh:path vg:evidenceLine ; sh:minCount 1 ; sh:maxCount 1 ; sh:datatype xsd:string ; sh:minLength 1 ] ;\n    \
sh:property [ sh:path vg:atCommit ; sh:minCount 1 ; sh:maxCount 1 ; sh:datatype xsd:string ; sh:pattern \"^[0-9a-f]{40}$\" ] .\n";

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TraceLink {
    pub item: IntentId,
    pub place: String,
    pub file: String,
    pub evidence_line: String,
    pub commit: String,
}

impl TraceLink {
    pub const NAMESPACE: &'static str = "urn:vg:trace:";

    #[must_use]
    pub fn make_iri(&self) -> String {
        let key = format!("{}\n{}\n{}", self.item.format_iri(), self.place, self.file);
        format!(
            "{}{}-{}",
            Self::NAMESPACE,
            self.item.read_text(),
            shorten_hash(&key)
        )
    }
}

#[must_use]
pub fn write_trace_link(link: &TraceLink) -> String {
    format!(
        "<{}> a vg:TraceLink ;\n    vg:traces <{}> ;\n    vg:place {} ;\n    vg:inFile {} ;\n    vg:evidenceLine {} ;\n    vg:atCommit {} .\n",
        link.make_iri(),
        link.item.format_iri(),
        write_literal(&link.place),
        write_literal(&link.file),
        write_literal(&link.evidence_line),
        write_literal(&link.commit)
    )
}

#[must_use]
pub fn write_trace_file(links: &[TraceLink]) -> String {
    let mut sorted: Vec<&TraceLink> = links.iter().collect();
    sorted.sort();
    sorted.dedup();
    let mut out = HEADER.to_owned();
    for link in sorted {
        let iri = link.make_iri();
        out.push_str(&format!(
            "\n# vg:begin <{iri}>\n{}# vg:end <{iri}>\n",
            write_trace_link(link)
        ));
    }
    out
}
