# 6. 기록기의 git 읽기

## id

6

## title

기록기의 git 읽기

## goal

기록기가 git만으로 commit의 파일, first-parent 순회, 얕은 clone 여부, 브랜치와 tip을 읽는다.

## units

D6, D10, D17, F1, F11, I2, I7

## files

- engine/crates/vg-cli/src/trace_git.rs
- engine/crates/vg-cli/src/main.rs

## blockers

5 (웨이브 W4. main.rs에는 mod 줄 하나만 더한다)

## checks

- engine/crates/vg-cli/src/trace_git.rs (파일 안의 시험)

## done-when

- [ ] git show C:./<path>와 git ls-tree -r C로 commit의 파일을 읽고, 같은 git blob은 다시 읽지 않는다.
- [ ] 기록 브랜치의 first-parent commit을 시작 commit 뒤부터 오래된 순으로 돌려준다.
- [ ] git rev-parse --is-shallow-repository가 true면 얕은 clone으로 알린다.
- [ ] 설정한 브랜치나 찾아본 이름들이 저장소에 없으면 그 값들을 담은 오류를 돌려준다.
- [ ] 모델 crate에 기대지 않고 git 실행 파일만 쓴다.
- [ ] main.rs에는 mod trace_git; 줄만 더하고 파일 안의 시험이 돈다.
