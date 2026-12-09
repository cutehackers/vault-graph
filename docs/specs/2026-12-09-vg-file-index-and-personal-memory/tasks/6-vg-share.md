# 작업 6. vg share로 team mode 파일로 옮기기

## id

6

## title

vg share로 team mode 파일로 옮기기

## goal

명령 한 번으로 hook과 MCP 등록, 무시 목록을 team mode로 옮긴다. git add나 commit은 하지 않는다.

## units

I6, I8, D13, F8, F9, A10, A11

## files

- engine/crates/vg-cli/src/share.rs
- engine/crates/vg-cli/src/main.rs (mod과 하위 명령 등록)
- engine/crates/vg-cli/src/setup.rs (합치기 함수 공개 범위 조정)
- engine/crates/vg-cli/tests/sharing.rs

## blockers

5

## checks

- engine/crates/vg-cli/tests/sharing.rs

## done-when

- [ ] vg share 뒤 hook은 settings.json에만 있고 settings.local.json에는 없다. .mcp.json에 vg 서버가 있고 claude mcp remove --scope local vg를 불렀다. .vg/.gitignore는 team 목록이고 HEAD와 git 색인은 그대로다 (A10).
- [ ] git 저장소가 아니면 0이 아닌 값으로 끝나고 아무것도 바꾸지 않는다. team 저장소에서 두 번째 호출은 어떤 파일도 바꾸지 않는다 (A11).
- [ ] .codex/와 .cursor/ 파일은 건드리지 않는다.
