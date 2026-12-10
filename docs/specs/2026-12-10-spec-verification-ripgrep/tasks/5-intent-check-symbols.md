# 5. Intent 항목 확인의 뼈대: 심볼, 파일만 적은 자리, at 경로

## id

5

## title

Intent 항목 확인의 뼈대: 심볼, 파일만 적은 자리, at 경로

## goal

at 자리의 정의 확인, 대체된 항목 건너뛰기, 파일이 없을 때의 Absence를 판정한다. 결과가 블록과 파일과 근거를 가지게 한다.

## units

I1, I3, D1, D4, D6, D8, D14, F6, F8, F15, A5, A19, A20

## design relations

M1 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M1)
M2 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M2)

## files

- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/intent_check.rs

## blockers

1, 2

## checks

- engine/crates/vg-verify/tests/intent_check.rs

## done-when

- [ ] IntentFinding이 결과 이름, 스펙 ID, 블록 ID, 자리, 파일, 근거 글, commit을 가지고 줄 번호가 없다.
- [ ] check_intent_items가 FileFacts만 보고 판정하고 시험은 손으로 만든 사실로 돈다.
- [ ] 정의 줄이 있으면 Convergence, 없으면 Absence다. impl Store 줄만 있어도 #Store는 Convergence다.
- [ ] 파일만 적은 자리와 줄 범위 자리는 파일이 있는지만 본다.
- [ ] 프로젝트 밖 경로, 빌드에 없는 언어(Kotlin 등), 모르는 확장자는 확인 못 함이고 언어 이름이나 확장자를 적는다.
- [ ] 대체된 항목은 건너뛴다.
- [ ] 결과를 이름, 스펙 ID, 블록 번호, 자리 순으로 정렬한다.
- [ ] 깨진 바이트는 대체 문자로 읽고, 구문 오류는 Absence 줄에 함께 적으며, 읽기 오류는 그 자리만 확인 못 함이다.
