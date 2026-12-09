# 작업 1. file-index 형식, 원본 지문, 색인 조회 구현

## id

1

## title

file-index 형식, 원본 지문, 색인 조회 구현

## goal

온톨로지 전체를 읽지 않고도 경로에서 term 묶음을 찾을 수 있다. 파일 hook을 빠르게 만들려는 1단계 Intent를 받친다.

## units

I1, D1, D2, D3, D5, F3, A1, A5

## files

- engine/crates/vg-verify/src/file_index.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/src/lookup.rs (함수 재사용을 위한 공개 범위 조정만)
- engine/crates/vg-verify/tests/file_index.rs

## blockers

없음

## checks

- engine/crates/vg-verify/tests/file_index.rs

## done-when

- [ ] 이름 표, term 묶음, 원본 지문(.vg/cache/file-index, 형식 번호 포함)을 만들고 읽는다.
- [ ] 경로 스무 개 이상에서 색인 답과 look_up_for_a_path 답이 같다 (A1).
- [ ] 원본 일곱 종류의 크기나 수정 시각이 바뀌면 낡음이고, 되돌리면 낡지 않음이다 (A5).
