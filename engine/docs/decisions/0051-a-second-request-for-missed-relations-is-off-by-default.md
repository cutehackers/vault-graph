# A second request for missed relations exists and is off

Status: Decided while building. It waits for the user's confirmation.

## Decision

`[build] ask_for_missed = true` makes `vg build` ask the generative model once more per chunk. The request shows the text and the terms and relations already found, and asks only for what is missing. A term with a known name and a relation between two terms that already have a relation are not added. The default is `false`.

A fact that was held because its sentence names one term is published when a later relation gives a sentence that names both, and the held copy is removed.

## Why

GraphRAG asks again for missed entities, and the local model returned an empty answer within one second for 6 of 10 chunks of `docs/adopting.md` in one run.

Measured with the local model on `docs/adopting.md` and a Korean document, two builds each:

| Second request | Seconds | Published facts | Held facts |
| --- | --- | --- | --- |
| off | 128, 122 | 29, 31 | 5, 4 |
| on | 231, 193 | 44, 42 | 18, 14 |

The 20 facts that only the second request gave were read one by one. 9 are right, such as "auth-api issues 토큰 발급" and "personal log keeps 8 MB". 3 are weak. 8 are wrong, such as "PATH is not on Claude Code" and "vg runs on repository". A build that takes 70% longer and adds as many wrong facts as right ones is not a default.

## Limits

The answer of the local server for one request changes between runs, so each number is one sample. Other models were not measured.
