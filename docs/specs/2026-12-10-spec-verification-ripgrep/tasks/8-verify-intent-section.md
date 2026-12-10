# 8. vg verify의 Intent layer 절과 출력

## id

8

## title

vg verify의 Intent layer 절과 출력

## goal

vg verify가 Intent 확인을 돌리고, 줄 번호 없는 정해진 형식으로 찍고, 아무것도 쓰지 않는다.

## units

D3, D7, D10, D18, F1, F2, I2, I4, A1, A2, A7, A8, A10

## design relations

M3 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M3)

## files

- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/intent.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-verify/tests/intent_check.rs

## blockers

1, 5, 7

## checks

- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-verify/tests/intent_check.rs

## done-when

- [ ] ontology 점검 다음에 "Intent layer" 절을 찍고 실패 수를 더한다. intent가 없으면 절을 찍지 않고 출력과 exit code가 전과 같다.
- [ ] 한 줄은 결과 이름, 스펙ID:블록ID, 파일, 근거 글을 탭으로 나누고 줄 번호가 어디에도 없다.
- [ ] Absence는 exit 1이다. 없는 파일은 Absence, ../other/x.rs는 확인 못 함이고 exit 0이며 출력 끝에 확인 못 함의 수가 나온다.
- [ ] 깨진 intent 파일은 이름이 든 실패 줄과 exit 1이다. 대체된 블록은 결과가 없다.
- [ ] 두 번 돌리면 같은 바이트이고 git status --short는 비어 있다.
- [ ] PATH에 git만 두고 모델 서버 설정 없이 끝나며 add하지 않은 새 파일의 정의도 근거로 나온다.
