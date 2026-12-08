# 0007. A command that marks one fact as replacing another

- Status: Done
- Area: Facts
- Added: 2026-12-08
- Closed by: `16ddb80`

## What is missing

Only a build marks a fact as replaced, in narrow cases: the sentence changed, or the user stated a new fact.

## Why it matters

A person who knows that a fact is outdated cannot say so directly.

## Done when

A command and a viewer action record that fact A replaces fact B, the old fact stops reaching the context, and the judgment is recorded.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0043](../decisions/0043-fact-lifetime.md)
- [decision 0052](../decisions/0052-a-stated-fact-can-replace-an-old-fact.md)

## Notes

- 2026-12-08: `vg facts replace <old> --with <new>` and 옛 사실 대신하기 in the viewer ([decision 0060](../decisions/0060-a-person-marks-one-fact-as-replacing-another.md)). Tests `a_person_says_in_the_terminal_that_one_fact_replaces_another_and_claude_stops_hearing_the_old_one` and `a_fact_is_marked_as_replacing_another_in_the_viewer_and_that_is_taken_back`. Run in a real project and a real browser ([verification](../verification.md)).
