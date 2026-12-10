# 6. 설계 관계 확인: 개념 지도와 연결 줄

## id

6

## title

설계 관계 확인: 개념 지도와 연결 줄

## goal

"A 개념 파일에 B로 가는 연결 줄이 있는가"를 판정한다. 주석 속 이름은 근거에서 뺀다.

## units

D2, D11, D19, D20, F5, F7, F9, F10, A9

## files

- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/intent_check.rs

## blockers

1, 2, 5

## checks

- engine/crates/vg-verify/tests/intent_check.rs

## done-when

- [ ] 개념 지도에서 A와 B의 파일을 얻고, 한 파일이 두 줄에 맞으면 먼저 맞은 줄의 개념에 속한다.
- [ ] B의 이름은 B 파일 이름, B가 정의한 이름, B의 경로다.
- [ ] rel과 상관없이 연결이 있으면 Convergence, 없으면 Absence다.
- [ ] 지도에 없는 개념의 관계는 확인 못 함이고 스펙 at에서 지도 줄 후보를 보여 준다. 후보가 없으면 "at 없음"을 찍는다.
- [ ] 맞는 파일이 없는 지도 줄은 Absence이고 근거는 지도 파일의 그 줄이다.
- [ ] 주석으로 끈 import와 문자열 속 이름은 근거가 아니고 문자열 속 파일 경로는 근거다.
