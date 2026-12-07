# A chunk is asked twice, and evidence is a sentence of the document

Status: Decided while building, from a measurement. Waits for the user's confirmation, because it changes "one model call per chunk".

## Decision

- The generative model is asked twice per chunk. The first request asks only for terms and relations. The second asks only for rules. Each request has its own instructions and its own JSON schema (`GraphExtraction`, `RuleExtraction`).
- A chunk is at most 1500 characters by default, and a small piece is joined to its neighbour below 300. Both numbers stay in `[build]` of the configuration.
- The evidence of a term or a fact is a sentence of the document:
  - A quote that differs from a passage of the chunk by a few words or by its markup is replaced by that passage. A passage is one to three sentences of one line. At least 85 % of the words must agree in order, and the quote must have four words or more.
  - A quote that is only a section heading is refused. A term with such a quote takes the sentence of a relation that names it, when there is one.
  - A relation may name a term the model left out of its term list. The term is kept when the sentence of the relation contains the name, and it takes that sentence as its evidence.
- The build report shows the quote of every refused item.

## Why

`vg build` on `docs/adopting.md` (about 9000 characters, local Qwen2.5 14B) gave 8 terms and 0 facts. The report said "the quote is not in the text" without the quote, so the cause was not visible. With the quote shown, three causes appeared:

1. The model returned relations with an empty quote, and few relations at all. Asked for terms and relations only, the same model returned 10 terms and 9 relations with exact quotes for the first 1500 characters. The rule part of the instructions is long, and with it in the same request the model spent its answer there.
2. With 4000 characters per chunk the model named 3 terms for the whole document. With 1500 it named 22. Microsoft's GraphRAG paper reports the same direction: chunks of 600 tokens gave about twice as many entity references as chunks of 2400 tokens (Edge et al., "From Local to Global", arXiv 2404.16130).
3. Some quotes were one character off ("SHA-265" for "SHA-256"), lacked the backticks of the text, or repeated a word. The fact was right and its evidence was thrown away.

After the change the same document gives 22 terms and 14 facts, each with a sentence of the document.

The stored evidence is the passage of the document and never the model's version of it. The check for "the sentence left the document" ([decision 0043](0043-fact-lifetime.md)) compares against the document, so a repaired quote must be the document's own text.

A heading is refused because it states nothing. The headings "Status", "Decision" and "Why" of a decision record had become terms with facts such as "Decision is part of Status" ([verification](../verification.md), fourth goal, scene 1).

## Cost

A build makes two model requests per chunk and has about 2.7 times as many chunks as before. Building `docs/adopting.md` went from 4 requests to 22. A build is a batch job that a person starts, and no check or hook waits for it.

## Not decided here

A fact is published even when its sentence does not name both of its terms, for example when the sentence says "It". One wrong fact of this kind was seen: the sentence was about another file. Whether such a fact is held for review is the user's decision.
