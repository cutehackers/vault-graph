# Model answers are saved and reused

Status: Decided while building. It adds a cache and changes no result.

## Decision

`vg build` saves every answer of the generative model under `.vg/cache/answers/`. The file name is a hash of the model name, the instructions, the text sent and the JSON schema. Before a request the build looks for that file and uses it when it holds valid JSON.

- `vg build --force` does not read the saved answers. It asks again and overwrites them.
- An answer that is not JSON is not saved, so a broken answer is asked again next time.
- The report ends with the number of reused answers.
- `cache/` is not committed, and deleting the folder only makes the next build slower.

## Why

Since [decision 0047](0047-two-requests-per-chunk-and-sentences-as-evidence.md) a document of 9000 characters needs 22 requests. A document is skipped only when its whole content is unchanged, so one corrected sentence sent all 22 again. The model runs at temperature 0, and three equal requests in a row gave the same answer. Later measurement showed that the answer of the local server can still differ after other requests: one chunk of `docs/adopting.md` gave 13 terms in one run and 2 in another. A saved answer therefore also makes a build repeatable.

Measured on `docs/adopting.md` with the local model: the first build took 65 seconds. After one added line the build took 3 seconds and reused 21 answers.

The name of the model is part of the hash, so another model is asked again. The instructions and the schema are part of it too, so a new engine version that changes them does not read old answers.

## Limits

A changed sentence can move the borders of the chunks around it, and then those chunks are asked again as well. Old answer files are never removed by the engine.
