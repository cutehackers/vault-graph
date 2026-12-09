# 작업 5. solo mode와 team mode별 hook·MCP 등록, 예전 항목 경고, 안내 문장

## id

5

## title

solo mode와 team mode별 hook·MCP 등록, 예전 항목 경고, 안내 문장

## goal

solo mode에서 vg setup 뒤 git status가 비어 있다. 다른 에이전트 설정 파일은 건드리지 않는다.

## units

I4, I5, D10, D11, D12, D18, D19, F5, F6, F7, F10, A6, A7, A8, A9, A12, A13, A17, A20

## files

- engine/crates/vg-cli/src/setup.rs
- engine/crates/vg-cli/tests/sharing.rs

## blockers

4

## checks

- engine/crates/vg-cli/tests/sharing.rs

## done-when

- [ ] 가짜 claude와 전역 ignore를 쓴 시험에서 solo mode setup 뒤 git status --porcelain이 비고, hook은 settings.local.json에 있고 claude mcp add --scope local을 받았다. 프로젝트 .gitignore, .git/info/exclude, .claude/.gitignore는 없거나 그대로다 (A6).
- [ ] claude 명령이 없어도 setup은 0으로 끝나고 칠 명령을 출력한다 (A7).
- [ ] git 저장소가 아닌 폴더는 solo mode로 설치되고 (A8), ontology가 commit된 저장소는 team mode로 설치된다 (A9).
- [ ] 팀 파일의 예전 vg 항목은 바이트 하나 바꾸지 않고 파일 이름과 hook이 두 번 돌 수 있다는 경고를 낸다 (A12).
- [ ] 하위 폴더 setup은 settings.local.json과 local 등록만 만든다 (A13).
- [ ] --codex와 --cursor 파일은 지금과 같고 solo mode에서는 git에 보인다고 알린다. 두 폴더에 .gitignore는 없다 (A17).
- [ ] settings.local.json이 무시되지 않으면 안내만 출력한다 (A20).
