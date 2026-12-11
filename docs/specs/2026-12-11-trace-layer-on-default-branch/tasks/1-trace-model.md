# 1. Trace 연결 모델, Turtle 렌더러, 모양 글

## id

1

## title

Trace 연결 모델, Turtle 렌더러, 모양 글

## goal

TraceLink를 만들고, 안정된 IRI를 주고, 바이트까지 같은 Turtle로 쓰고, SHACL 모양 글 상수를 갖는다.

## units

D5, D16, I1, I4

## files

- engine/crates/vg-model/src/trace.rs
- engine/crates/vg-model/src/lib.rs
- engine/crates/vg-model/src/vocab.rs
- engine/crates/vg-model/tests/trace.rs

## blockers

(없음) 웨이브 W1

## checks

- engine/crates/vg-model/tests/trace.rs

## done-when

- [ ] 연결 IRI는 urn:vg:trace:<spec-id>-<block-id>-<항목, 자리, 파일의 해시 8자리>이고 줄과 commit이 바뀌어도 같다.
- [ ] 연결은 항목, 자리, 파일 순으로 정렬되고 # vg:begin/# vg:end로 감싸이며 시각이나 사람 이름이 없다.
- [ ] 모양 글 상수가 4절 표의 개수(traces, place, inFile, evidenceLine, atCommit 각각 정확히 1)를 담는다.
