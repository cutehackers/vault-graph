"""Run every measurement for one local model: entities, relations with reference entities,
and relations with the model's own entities. Each result is appended to eval/results/history.jsonl.

The script starts llama-server with the given model file, waits until it answers, runs the
three steps on one pilot round, and stops the server.

Usage: python eval/experiments/measure.py --model-file ~/llm/models/X.gguf --label x --round 3
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent


def wait_until_ready(port: int, seconds: int = 300) -> None:
    for _ in range(seconds // 2):
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=2) as resp:
                if b"ok" in resp.read():
                    return
        except OSError:
            pass
        time.sleep(2)
    raise SystemExit("llama-server가 준비되지 않았다.")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--model-file", type=Path, required=True)
    parser.add_argument("--label", required=True, help="기록에 남길 모델 이름")
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--context", type=int, default=16384)
    parser.add_argument("--passes", choices=["1", "2"], default="2", help="관계를 고르는 횟수")
    parser.add_argument("--note", default="")
    args = parser.parse_args()

    # --jinja: Gemma 4 needs the chat template of the model file.
    server = subprocess.Popen(
        [
            "llama-server",
            "-m",
            str(args.model_file.expanduser()),
            "-c",
            str(args.context),
            "-fa",
            "on",
            "--parallel",
            "1",
            "--port",
            str(args.port),
            "--jinja",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        wait_until_ready(args.port)
        common = [
            "--round",
            str(args.round),
            "--label",
            args.label,
            "--base-url",
            f"http://127.0.0.1:{args.port}/v1",
            "--note",
            args.note,
        ]
        steps = [
            ["entity_step.py", *common],
            ["relation_step.py", *common, "--entities", "gold", "--passes", args.passes],
            ["relation_step.py", *common, "--entities", "own", "--passes", args.passes],
        ]
        for step in steps:
            subprocess.run([sys.executable, str(HERE / step[0]), *step[1:]], check=True)
    finally:
        server.terminate()
        server.wait(timeout=30)


if __name__ == "__main__":
    main()
