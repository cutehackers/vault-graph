# 9. verify의 Broken trace, vg trace status, doctor

## id

9

## title

verify의 Broken trace, vg trace status, doctor

## goal

손으로 고쳤거나 깨진 Trace 파일은 verify에서 실패하고, 사람이 vg trace status와 doctor로 기록 상태를 본다.

## units

D12, D14, D20, F1, F6, I1, A8, A24

## files

- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/setup.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/tests/commands.rs
- engine/crates/vg-cli/tests/trace.rs

## blockers

8 (웨이브 W6. tests/trace.rs는 8번 작업 뒤에 이어 쓴다)

## checks

- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/tests/commands.rs
- engine/crates/vg-cli/tests/trace.rs

## done-when

- [ ] vg verify가 Trace 파일 전체에 모양 검사를 해 위반마다 줄 번호 없는 Broken trace 줄을 찍고 실패로 세며 exit 1이다. Trace 파일이 없으면 출력이 전과 같다.
- [ ] vg doctor가 같은 파일을 알리고 "vg trace record로 다시 만듦"을 찍으며, 기록 브랜치가 없는 경우도 알린다.
- [ ] 손으로 근거 줄을 지운 파일은 verify에서 실패하고, 이어서 vg trace record를 돌리면 원래 바이트로 돌아온다.
- [ ] vg trace status와 vg doctor가 running, done, failed 각각에서 상태, 마지막 commit, 건수를 찍고 failed면 오류 글도 찍는다.
