"""Experiment: turn the free predicates of the judged relationships into a relation list.

Input is `eval/unseen` (907 judged relationships, 468 distinct predicates). No verdict is read
before the last step, so the list is built the way it would be built without judgments.

1. define: the model writes one definition per predicate from up to three examples, and says
   whether the predicate is a negation.
2. group: predicates are taken by frequency. Each is compared with the relation types found so
   far and is the same as one, its inverse, a special case of one, or a new type.
3. kinds: every entity gets one of the six kinds of the built-in schema.
4. limits: for each relation type the model lists the kinds its subject and object may be.
5. report: counts wrong relationships per signal (negation, small type, kind outside limits).

Each step saves its answers under `eval/experiments/relation_list/` and skips what is saved.

    python eval/experiments/relation_list.py            # all steps, needs llama-server
    python eval/experiments/relation_list.py --report   # only step 5
"""

from __future__ import annotations

import argparse
import json
from collections import Counter
from pathlib import Path
from typing import Any

from pydantic import BaseModel

from ontology_extraction.llm import LlamaServerClient, LlmError, ask_model
from ontology_extraction.schema import CORE, KIND_SYSTEM, KIND_TASK, KindList, _kind_schema

HERE = Path(__file__).parent
OUT = HERE / "relation_list"
UNSEEN = HERE.parent / "unseen"
KINDS = [k.name for k in CORE.kinds]
KIND_LINES = "\n".join(f"- {k.name}: {k.definition}" for k in CORE.kinds)
ASK = {"temperature": 0.0, "max_tokens": 1500, "max_retries": 1}

DEFINE_SYSTEM = """\
You write dictionary entries for the relation names of a knowledge graph. Each relation name \
links a subject to an object.
"""

DEFINE_TASK = """\
Each numbered relation name below comes with statements that use it, written as \
subject | relation | object, and the sentence each statement was taken from.

For each relation name give:
- definition: one English sentence that says what the relation states about its subject and \
its object. Start with "The subject". Describe what the name means in these statements, not \
the rest of what the sentences say.
- negated: true when the relation states that something does not happen, is not done or is \
not the case; false otherwise.

{items}

Return exactly one entry per number."""

GROUP_SYSTEM = """\
You maintain the list of relation types of a knowledge graph. A new relation name arrives \
with its definition and you decide whether a listed type already covers it.
"""

GROUP_TASK = """\
Relation types so far:
{types}

New relation name: {name}
Definition: {definition}
Used in:
{examples}

Choose one:
- same: a listed type means the same thing, with subject and object in the same order.
- inverse: a listed type means the same thing with subject and object swapped.
- narrower: the new relation is a special case of a listed type, in the same order.
- none: no listed type fits. Do not pick a type only because it is the closest one.

Give the number of the listed type, or 0 for none."""

LIMIT_SYSTEM = """\
You decide what kinds of things a relation of a knowledge graph can link.
"""

LIMIT_TASK = """\
Kinds:
{kinds}

For each numbered relation type, list the kinds its subject can be and the kinds its object \
can be. List a kind only when the relation makes sense for it. List all kinds when any kind \
fits.

{items}

Return exactly one entry per number."""


class Definition(BaseModel):
    number: int
    definition: str
    negated: bool


class DefinitionList(BaseModel):
    items: list[Definition]


class GroupChoice(BaseModel):
    choice: str
    number: int


class Limit(BaseModel):
    number: int
    subject_kinds: list[str]
    object_kinds: list[str]


class LimitList(BaseModel):
    items: list[Limit]


def load() -> tuple[list[dict[str, Any]], dict[str, dict[str, dict[str, Any]]]]:
    rels: list[dict[str, Any]] = []
    entities: dict[str, dict[str, dict[str, Any]]] = {}
    for path in sorted(UNSEEN.glob("*/*.json")):
        doc = json.loads(path.read_text(encoding="utf-8"))
        key = f"{path.parent.name}/{path.stem}"
        entities[key] = {e["name"]: e for e in doc["entities"]}
        rels += [{**r, "doc": key} for r in doc["relationships"]]
    return rels, entities


def saved(name: str) -> dict[str, Any]:
    path = OUT / name
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}


def save(name: str, data: Any) -> None:
    OUT.mkdir(exist_ok=True)
    text = json.dumps(data, ensure_ascii=False, indent=1, sort_keys=True)
    (OUT / name).write_text(text + "\n", encoding="utf-8")


def list_schema(n: int, fields: dict[str, Any]) -> dict[str, Any]:
    item = {
        "type": "object",
        "properties": {"number": {"type": "integer", "minimum": 1, "maximum": n}, **fields},
        "required": ["number", *fields],
        "additionalProperties": False,
    }
    return {
        "type": "object",
        "properties": {"items": {"type": "array", "items": item, "minItems": n, "maxItems": n}},
        "required": ["items"],
        "additionalProperties": False,
    }


def examples(rels: list[dict[str, Any]], limit: int = 3) -> str:
    lines = []
    for r in rels[:limit]:
        quote = " ".join(r["quote"].split())[:220]
        lines.append(f'  {r["source"]} | {r["predicate"]} | {r["target"]}  <- "{quote}"')
    return "\n".join(lines)


def define(client: LlamaServerClient, by_pred: dict[str, list[dict[str, Any]]]) -> None:
    done = saved("definitions.json")
    todo = [p for p in by_pred if p not in done]
    for start in range(0, len(todo), 6):
        batch = todo[start : start + 6]
        items = "\n\n".join(f"{i}. {p}\n{examples(by_pred[p])}" for i, p in enumerate(batch, 1))
        fields = {"definition": {"type": "string"}, "negated": {"type": "boolean"}}
        try:
            answer, _ = ask_model(
                client,
                [
                    {"role": "system", "content": DEFINE_SYSTEM},
                    {"role": "user", "content": DEFINE_TASK.format(items=items)},
                ],
                DefinitionList,
                list_schema(len(batch), fields),
                **ASK,
            )
        except LlmError as e:
            print("define failed:", batch, e, flush=True)
            continue
        for item in answer.items:
            if 1 <= item.number <= len(batch):
                done[batch[item.number - 1]] = {
                    "definition": item.definition.strip(),
                    "negated": item.negated,
                }
        save("definitions.json", done)
        print(f"define {len(done)}/{len(by_pred)}", flush=True)


def group(client: LlamaServerClient, by_pred: dict[str, list[dict[str, Any]]]) -> None:
    defs = saved("definitions.json")
    state = saved("groups.json") or {"types": [], "map": {}}
    types: list[str] = state["types"]
    mapping: dict[str, dict[str, Any]] = state["map"]
    schema = {
        "type": "object",
        "properties": {
            "choice": {"type": "string", "enum": ["same", "inverse", "narrower", "none"]},
            "number": {"type": "integer", "minimum": 0},
        },
        "required": ["choice", "number"],
        "additionalProperties": False,
    }
    for pred, uses in by_pred.items():
        if pred in mapping or pred not in defs:
            continue
        if defs[pred]["negated"]:
            mapping[pred] = {"type": None, "choice": "negated"}
            continue
        choice, number = "none", 0
        if types:
            listed = "\n".join(f"{i}. {t}: {defs[t]['definition']}" for i, t in enumerate(types, 1))
            task = GROUP_TASK.format(
                types=listed,
                name=pred,
                definition=defs[pred]["definition"],
                examples=examples(uses, 2),
            )
            try:
                answer, _ = ask_model(
                    client,
                    [
                        {"role": "system", "content": GROUP_SYSTEM},
                        {"role": "user", "content": task},
                    ],
                    GroupChoice,
                    schema,
                    **ASK,
                )
                choice, number = answer.choice, answer.number
            except LlmError as e:
                print("group failed:", pred, e, flush=True)
                continue
        if choice == "none" or not 1 <= number <= len(types):
            types.append(pred)
            mapping[pred] = {"type": pred, "choice": "new"}
        else:
            mapping[pred] = {"type": types[number - 1], "choice": choice}
        save("groups.json", {"types": types, "map": mapping})
        print(f"group {len(mapping)}/{len(by_pred)} types={len(types)}", flush=True)
    save("groups.json", {"types": types, "map": mapping})


def kinds(client: LlamaServerClient, entities: dict[str, dict[str, dict[str, Any]]]) -> None:
    done = saved("kinds.json")
    for doc, ents in entities.items():
        got = done.setdefault(doc, {})
        todo = [n for n in ents if n not in got]
        for start in range(0, len(todo), 20):
            batch = todo[start : start + 20]
            lines = []
            for name in batch:
                terms = ", ".join(ents[name].get("terms", [])[:2])
                head = f"- {name} ({terms})" if terms else f"- {name}"
                lines.append(f"{head}: {ents[name].get('definition', '')[:200]}")
            task = KIND_TASK.format(kinds=KIND_LINES, entities="\n".join(lines))
            try:
                answer, _ = ask_model(
                    client,
                    [{"role": "system", "content": KIND_SYSTEM}, {"role": "user", "content": task}],
                    KindList,
                    _kind_schema(batch, KINDS),
                    **ASK,
                )
            except LlmError as e:
                print("kinds failed:", doc, e, flush=True)
                continue
            for c in answer.kinds:
                got[c.name] = c.kind
            save("kinds.json", done)
        print(f"kinds {doc} {len(got)}/{len(ents)}", flush=True)


def limits(client: LlamaServerClient) -> None:
    defs = saved("definitions.json")
    types: list[str] = saved("groups.json")["types"]
    done = saved("limits.json")
    todo = [t for t in types if t not in done]
    kind_enum = {"type": "array", "items": {"type": "string", "enum": KINDS}}
    for start in range(0, len(todo), 8):
        batch = todo[start : start + 8]
        items = "\n".join(f"{i}. {t}: {defs[t]['definition']}" for i, t in enumerate(batch, 1))
        try:
            answer, _ = ask_model(
                client,
                [
                    {"role": "system", "content": LIMIT_SYSTEM},
                    {"role": "user", "content": LIMIT_TASK.format(kinds=KIND_LINES, items=items)},
                ],
                LimitList,
                list_schema(len(batch), {"subject_kinds": kind_enum, "object_kinds": kind_enum}),
                **ASK,
            )
        except LlmError as e:
            print("limits failed:", batch, e, flush=True)
            continue
        for item in answer.items:
            if 1 <= item.number <= len(batch):
                done[batch[item.number - 1]] = {
                    "subject": sorted(set(item.subject_kinds)),
                    "object": sorted(set(item.object_kinds)),
                }
        save("limits.json", done)
        print(f"limits {len(done)}/{len(types)}", flush=True)


def report(rels: list[dict[str, Any]]) -> None:
    defs, groups = saved("definitions.json"), saved("groups.json")
    kind_of, limit_of = saved("kinds.json"), saved("limits.json")
    mapping = groups["map"]
    size = Counter(mapping[r["predicate"]]["type"] for r in rels if r["predicate"] in mapping)
    rows: dict[str, list[int]] = {}

    def add(label: str, wrong: bool) -> None:
        row = rows.setdefault(label, [0, 0])
        row[0] += 1
        row[1] += wrong

    for r in rels:
        wrong = not r["verdict"].startswith("true")
        m = mapping.get(r["predicate"])
        add("all judged", wrong)
        if m is None:
            add("no definition", wrong)
            continue
        if m["type"] is None:
            add("negated predicate", wrong)
            continue
        n = size[m["type"]]
        add("type used once" if n == 1 else "type used 2-4" if n < 5 else "type used 5+", wrong)
        ends = (
            (r["target"], r["source"]) if m["choice"] == "inverse" else (r["source"], r["target"])
        )
        lim = limit_of.get(m["type"])
        got = [kind_of.get(r["doc"], {}).get(e) for e in ends]
        if lim is None or None in got:
            add("kinds unknown", wrong)
            continue
        fits = got[0] in lim["subject"] and got[1] in lim["object"]
        add("kinds inside limits" if fits else "kinds outside limits", wrong)
        for flag in ("passed_other_checks", "accepted"):
            if r[flag]:
                add(f"  {flag}: {'inside' if fits else 'outside'}", wrong)

    preds = {r["predicate"] for r in rels}
    top = sum(n for _, n in size.most_common(20) if _ is not None)
    print(f"predicates {len(preds)}, defined {len(defs)}, relation types {len(groups['types'])}")
    print(f"choices {dict(Counter(m['choice'] for m in mapping.values()))}")
    print(f"relationships in the 20 largest types: {top} of {len(rels)}")
    print(f"{'group':38} {'n':>5} {'wrong':>6} {'share':>7}")
    for label, (n, wrong) in rows.items():
        print(f"{label:38} {n:5d} {wrong:6d} {wrong / n:7.1%}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", action="store_true")
    parser.add_argument("--base-url", default="http://127.0.0.1:8080/v1")
    args = parser.parse_args()
    rels, entities = load()
    count = Counter(r["predicate"] for r in rels)
    by_pred: dict[str, list[dict[str, Any]]] = {p: [] for p, _ in count.most_common()}
    for r in rels:
        by_pred[r["predicate"]].append(r)
    if not args.report:
        client = LlamaServerClient(base_url=args.base_url)
        define(client, by_pred)
        group(client, by_pred)
        kinds(client, entities)
        limits(client)
        print(f"calls {client.usage.calls}", flush=True)
    report(rels)


if __name__ == "__main__":
    main()
