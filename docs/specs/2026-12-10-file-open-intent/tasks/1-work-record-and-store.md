# 1. 작업 기록 칸과 저장소의 코드 위치 읽기

## id

1

## title

작업 기록 칸과 저장소의 코드 위치 읽기

## goal

내보내기 JSON의 선택 칸 work를 읽어 intent 파일에 저장하고, 저장소가 항목의 at, 종류, 제목, 대체 관계, 작업 기록을 읽게 한다. 파일 색인과 관찰 쪽이 이 값을 쓸 수 있게 된다.

## units

D7, A8

## design relations

M2 (bake spec show로 읽는다: bake spec show 2026-12-10-file-open-intent M2)
M4 (bake spec show로 읽는다: bake spec show 2026-12-10-file-open-intent M4)

## files

- engine/crates/vg-model/src/intent.rs
- engine/crates/vg-model/src/turtle.rs
- engine/crates/vg-model/src/vocab.rs
- engine/docs/schema/spec-export.schema.json
- engine/crates/vg-store/src/intent.rs

## blockers

없음

## checks

- engine/crates/vg-model/src/intent.rs

## done-when

- [ ] WorkRecord(items, files)와 SpecExport.work가 선택 칸으로 들어가고, work가 없는 JSON은 지금처럼 읽힌다.
- [ ] items가 그 스펙에 없는 블록이면 work[0].items[1] 같은 칸 경로를 담은 오류로 거절한다.
- [ ] 작업 기록이 intent 파일에 같은 순서로 저장되고, 같은 JSON은 같은 바이트를 만든다.
- [ ] 형식 번호는 1 그대로이고, cargo xtask schema로 다시 만든 스키마 파일이 새 칸을 보여 준다.
- [ ] Store가 항목의 ID, 스펙, 블록 ID, 종류, 제목, at, 대체하는 항목, 작업 기록을 읽는다.
- [ ] 깨진 intent 파일은 건너뛰고 stderr에 한 줄만 남긴다.
