# 10. 새 연결 찾기 (Divergence 보고)

## id

10

## title

새 연결 찾기 (Divergence 보고)

## goal

PR diff에서 지도에 든 파일의 더한 연결 줄을 읽어 스펙에 없는 개념 쌍을 보고만 한다.

## units

D9, D15, F4, A6

## design relations

M4 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M4)

## files

- engine/crates/vg-verify/src/new_links.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/tests/verify.rs

## blockers

6, 8

## checks

- engine/crates/vg-cli/tests/verify.rs

## done-when

- [ ] read_added_lines가 --base나 기본 merge-base부터 HEAD까지 diff의 더한 줄을 읽는다.
- [ ] 지도 파일의 더한 연결 줄이 다른 개념의 이름이나 경로를 담고 그 쌍의 관계가 어느 스펙에도 없으면 Divergence이고 exit code는 그대로다.
- [ ] 지도 밖 파일의 import는 나오지 않는다.
- [ ] git 저장소가 아니거나 기준 commit을 찾지 못하면 까닭 한 줄을 찍고 다른 확인은 그대로 하며 commit 칸을 비운다.
