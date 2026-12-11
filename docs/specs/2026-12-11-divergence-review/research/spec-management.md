# 설계 관계는 지금 어디에 있고 어떻게 바뀌는가

O5에 사람이 "스펙을 관리하는 근본적인 방법을 제안하라"고 답했다. 213d93f의 엔진과 bake 0.9.2를 읽고 적었다.

### X20. 지금 "설계된 관계"는 승인된 변경 스펙들의 M 블록을 모은 것이다
- source: engine/crates/vg-verify/src/new_links.rs:40-54@213d93f, engine/docs/decisions/0067-intent-layer-from-a-bake-spec.md:9-13@213d93f

`list_spec_pairs`는 모든 intent 파일의 M 블록 중 대체되지 않은 것을 모은다. intent 파일 하나는 승인된 bake 스펙 하나다. 프로젝트 전체의 설계 관계를 한곳에 적은 파일은 없다. 변경 스펙마다 흩어진 블록의 합이 곧 설계다.

### X21. 승인된 스펙은 고치지 않고, 바꾸려면 새 스펙 한 판을 쓴다
- source: bake 0.9.2 agents/bake-specifier.md:59-79, bake 0.9.2 lib/node/commands/spec.ts:320-345

bake는 다음 일을 새 스펙으로 하고, 옛 블록은 `replaces`로 대체한다. 스펙을 고치거나 블록 하나를 더하는 명령은 없다. 승인은 스펙 게이트에서 하고, `bake spec mark approved`가 `vg intent import`를 부른다.

### X22. reflexion model은 설계 모델 하나, 지도 하나, 코드 모델 하나를 비교하고, 받아들인 Divergence는 설계 모델에 넣는다
- source: engine/docs/decisions/0070-relations-are-checked-on-a-graph-of-resolved-imports.md:7@213d93f, Murphy, Notkin, Sullivan (1995) "Software Reflexion Models"

5단계는 이 비교의 용어를 썼다. 원래 방법에서 설계 모델은 시스템 하나에 하나이고, 엔지니어가 Divergence를 보고 그 모델을 고치거나 코드를 고치며 반복한다. vg에는 지도(`.vg/ontology/concepts`)와 코드 모델(매번 그림)은 하나씩 있다. 설계 모델만 변경 스펙마다 흩어져 있다.

### X23. 사람의 한 문장으로 프로젝트 기억을 바꾸는 길이 이미 있다
- source: engine/docs/decisions/0040-batch-review-by-the-users-words.md:5-13@213d93f, engine/docs/decisions/0045-judgments-are-recorded.md@213d93f

종류와 관계 정의는 사람의 원문 한 문장으로 승인되어 틀(frame.ttl)에 들어간다. 판단은 judgments.jsonl에 원문과 함께 남는다. 틀은 변경 스펙 없이 프로젝트 단위로 쌓인다.
