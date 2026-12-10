# 1. 개념 지도와 intent 항목의 check, covers 읽기 (vg-store)

## id

1

## title

개념 지도와 intent 항목의 check, covers 읽기 (vg-store)

## goal

개념 지도와 수용 기준의 check, covers를 저장소에서 꺼낼 수 있다. 개념의 코드 자리를 한 번만 적게 하는 의도를 맡는다.

## units

D5, D19

## design relations

M5 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M5)
M6 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M6)

## files

- engine/crates/vg-store/src/concepts.rs
- engine/crates/vg-store/src/intent.rs
- engine/crates/vg-store/src/lib.rs
- engine/crates/vg-store/tests/concepts.rs
- engine/crates/vg-store/tests/intent_entry.rs

## blockers

없음

## checks

- engine/crates/vg-store/tests/concepts.rs
- engine/crates/vg-store/tests/intent_entry.rs

## done-when

- [ ] .vg/ontology/concepts의 `개념 이름: 패턴 패턴` 줄을 읽고 ConceptMap이 개념마다 패턴 목록을 돌려준다.
- [ ] 패턴은 파일 경로, 끝이 /인 폴더, *, **만 받고 새 crate 없이 맞춘다.
- [ ] !나 [abc]가 든 줄은 잘못된 줄로 알린다(스펙 D19).
- [ ] IntentEntry가 covers 대상과 vg:fields의 check 값을 가진다.
- [ ] 지도 파일이 없을 때와 줄이 깨졌을 때를 시험한다.
- [ ] 두 테스트 파일이 통과한다.
