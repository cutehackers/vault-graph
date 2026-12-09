# 9. vg 문서와 실제 스펙 끝에서 끝까지 확인 (vg)

## id

9

## title

vg 문서와 실제 스펙 끝에서 끝까지 확인 (vg)

## goal

문서에 Intent layer가 적히고 이 스펙 자신이 게이트 보고와 승인을 거쳐 Intent layer가 되는지 확인한다.

## units

D3, D18, I9, A12, A18

## files

- engine/ARCHITECTURE.md
- engine/docs/decisions/0067-intent-layer-from-a-bake-spec.md
- engine/docs/decisions/README.md

## blockers

6, 7, 8

## checks

- 수동: engine/ARCHITECTURE.md의 Intent layer 절, engine/docs/decisions/0067 파일과 README 행을 읽는다
- 수동: vg 저장소에서 bake spec intent 2026-12-09-intent-layer-from-bake-spec check와 import를 돌리고, 스펙 게이트를 한 번 승인해 intent 파일이 생기는지 본다

## done-when

- [ ] ARCHITECTURE.md에 Intent layer 절이 있고 파일 위치, 두 명령, 보고 이름 다섯, 경고 줄, 형식 번호를 적는다.
- [ ] Not built yet에 bake 쪽 상태를 맞게 적는다.
- [ ] 결정 0067 파일과 README 행이 있다.
- [ ] 낱말은 Intent layer와 intent를 쓴다.
- [ ] check는 보고 줄만 내고 .vg가 바뀌지 않는다.
- [ ] 승인 뒤 .vg/ontology/intent/2026-12-09-intent-layer-from-bake-spec.ttl이 생긴다.
- [ ] vg 코드에 bake 폴더 경로가 없고 bake 코드에 .vg 파일 쓰기가 없다.
