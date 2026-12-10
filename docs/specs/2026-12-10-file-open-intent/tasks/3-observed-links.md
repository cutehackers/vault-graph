# 3. 기본 브랜치 commit에서 관찰한 연결과 측정

## id

3

## title

기본 브랜치 commit에서 관찰한 연결과 측정

## goal

불변 조건과 설계 결정이 실제로 구현한 파일을 열 때 건네지게 한다. 작업 기록과 Implements 줄에서 연결을 얻어 .vg/cache/intent-links에 둔다.

## units

D6, D7, D8, D9, D10, D11, D12, D13, A3, A4, A5, A6, A7

## design relations

M5 (bake spec show로 읽는다: bake spec show 2026-12-10-file-open-intent M5)

## files

- engine/crates/vg-cli/src/links.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/links.rs
- engine/crates/vg-cli/tests/hooks.rs
- engine/xtask/src/main.rs

## blockers

1, 2

## checks

- engine/crates/vg-cli/tests/links.rs
- engine/crates/vg-cli/tests/hooks.rs
- engine/xtask/src/main.rs

## done-when

- [ ] 기본 브랜치를 origin/HEAD, origin/main, origin/master, main, master 순서로 찾는다. 찾지 못하거나 git 저장소가 아니면 관찰하지 않고 at 연결만 쓴다.
- [ ] 작업 기록은 first-parent commit을 오래된 순서로 보고, 처음 나타난 commit이 바꾼 파일과 겹치는 files에만 연결한다.
- [ ] Implements 줄은 그 줄이 든 commit이 바꾼 파일에 연결한다. 연결의 출발점은 그 commit을 들여온 first-parent commit이다. merge로 들어온 branch commit과 squash commit도 본다. 없는 항목을 가리키는 값은 그 값만 건너뛴다.
- [ ] 두 곳의 연결을 합치고 겹친 것은 하나로 센다.
- [ ] 관찰한 연결로는 불변 조건과 설계 결정만 건넨다.
- [ ] 이름이 바뀐 파일은 git diff -M으로 새 경로를 따라가고, 지워진 파일은 표에서 뺀다. at에서 온 연결은 옮기지 않는다.
- [ ] 기본 브랜치 끝 commit이나 intent 파일이 바뀌었을 때만 .vg/cache/intent-links를 다시 만든다. 지난번 끝 commit 이후의 commit만 더 읽는다.
- [ ] cache를 지워도 같은 표가 다시 만들어지고, 관찰한 뒤 git status --short가 비어 있다.
- [ ] A3, A5, A6, A7 시험이 통과한다.
- [ ] cargo xtask measure의 파일 열기 중앙값이 Intent 항목과 관찰한 연결을 더해도 10ms 이하다(A4).
- [ ] cargo xtask ci가 통과한다.
