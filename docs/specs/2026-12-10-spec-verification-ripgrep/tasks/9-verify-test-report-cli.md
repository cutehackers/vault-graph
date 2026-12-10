# 9. 불변 조건과 설계 관계를 CLI에서 확인 (--test-report)

## id

9

## title

불변 조건과 설계 관계를 CLI에서 확인 (--test-report)

## goal

--test-report 옵션을 받고 설계 관계와 불변 조건의 판정을 CLI 출력까지 이어서 확인한다.

## units

D12, A3, A4, A14, F11

## files

- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-verify/tests/intent_check.rs

## blockers

7, 8, 10

## checks

- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-verify/tests/intent_check.rs

## done-when

- [ ] --test-report 파일을 읽어 글로 vg-verify에 넘긴다. 파일이 없거나 JUnit XML로 읽히지 않으면 실패 한 줄과 exit 1이다.
- [ ] 보고서의 failure testcase는 Invariant violation과 이름이 나오고 exit 1이다. 맞는 이름이 없으면 Absence다.
- [ ] 지도의 파일에 든 연결 줄로 설계 관계가 통과하고, 지도에 없는 개념은 후보와 함께 확인 못 함으로 나온다.
- [ ] ID로 시작하는 테스트 이름이 있으면 Convergence이고 테스트 프로세스는 뜨지 않는다.
