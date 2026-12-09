# 1. SpecExport 계약 타입과 검증과 schema (vg)

## id

1

## title

SpecExport 계약 타입과 검증과 schema (vg)

## goal

bake가 보낸 JSON을 vg가 정해진 모양으로 읽고 틀린 JSON은 칸 이름과 함께 거절한다. 두 저장소가 만나는 경계를 만든다.

## units

D4, D5, D13, D14, D17, F1, F2, F3, A7

## design relations

M1 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M1)

## files

- engine/crates/vg-model/src/intent.rs
- engine/crates/vg-model/src/lib.rs
- engine/xtask/src/main.rs
- engine/docs/schema/spec-export.schema.json

## blockers

없음

## checks

- 수동: engine/에서 cargo xtask schema 뒤 engine/docs/schema/spec-export.schema.json이 생기고, cargo xtask ci가 이 파일의 오래됨까지 확인하며 통과한다

## done-when

- [ ] SpecExport 타입에 시각 칸이 없다.
- [ ] 형식 번호가 1보다 크면 읽지 않는다.
- [ ] 같은 블록 ID가 두 번 있으면 거절한다.
- [ ] 스펙 id가 날짜-slug 꼴이 아니거나 /, ..를 품으면 거절한다.
- [ ] 항목 IRI(urn:vg:intent:<spec-id>:<ID>의 Slug)를 만드는 함수가 있다.
- [ ] 여덟 종류 kind를 모두 받고, at은 어느 kind에 있어도 받는다.
- [ ] 오류 줄이 문제 칸을 적는다.
- [ ] schema 파일이 생기고 xtask ci가 오래됨을 잡는다.
