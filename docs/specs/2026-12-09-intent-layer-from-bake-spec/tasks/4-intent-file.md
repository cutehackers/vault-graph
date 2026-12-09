# 4. Intent 파일 쓰기와 경고 (vg)

## id

4

## title

Intent 파일 쓰기와 경고 (vg)

## goal

승인된 스펙이 .vg/ontology/intent/<spec-id>.ttl 한 파일로 남는다. 같은 입력이면 바이트가 같고 블록 ID로 원문 줄과 코드 위치를 찾는다.

## units

I1, I5, I6, D6, D7, D8, D12, F4, F6, F8, F9

## design relations

M2, M3 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M2 M3)

## files

- engine/crates/vg-model/src/turtle.rs
- engine/crates/vg-model/src/vocab.rs
- engine/crates/vg-store/src/intent.rs
- engine/crates/vg-store/src/lib.rs

## blockers

1

## checks

- 수동: engine/에서 cargo test -p vg-model -p vg-store (끝에서 끝까지 시험은 작업 6의 engine/crates/vg-cli/tests/intent.rs가 맡는다)

## done-when

- [ ] 항목 순서가 kind 글자(D, I, A, F, R, X, O, M)와 번호 크기 순이다.
- [ ] 항목마다 vg:begin과 vg:end 표시 줄이 있다.
- [ ] 파일 안에 시각, frame, term이 없다.
- [ ] 잠금을 잡고 임시 파일에 쓴 뒤 이름을 바꾸며 2초 넘게 잠겨 있으면 오류를 낸다.
- [ ] replaces는 vg:supersedes 링크가 되고 없는 대상은 대체 대상 없음 줄로 보고한다.
- [ ] basis, depends, covers, decides는 대상 항목 링크가 되고 at은 글 그대로 남으며 나머지 필드는 쓰인 순서대로 남는다.
- [ ] at이 가리키는 파일이 없어도 확인하지 않는다.
- [ ] 다시 넣을 때 빠진 블록과 그 블록을 가리키던 다른 스펙의 링크를 각각 경고한다.
- [ ] intent 폴더 밖 파일은 건드리지 않는다.
