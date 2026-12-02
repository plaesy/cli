"""Read-latency probe for `plaesy server` (document API over HTTP).

Measures GET /v1/documents/{kind}/{id} with keep-alive connections. Each simulated user is a
thread holding one connection and sending one request at a time, so `--users` is the number of
requests in flight. Warm-up requests are sent first and not recorded.

Latency is measured on the client with time.perf_counter(), so it includes client overhead
(Python, socket, and JSON-free body read). Percentiles use the nearest-rank method:
the p-th percentile of N sorted samples is sample ceil(p * N).

Usage (stdlib only):

    python scripts/nfr/read_latency.py --base http://127.0.0.1:8790 --kind bench \
        --ids 100 --users 3 --requests 1000 --warmup 100 --runs 3 --label warm

Exit status is 1 when any request returns a non-200 status, so a failing server is never
reported as a latency result.
"""

from __future__ import annotations

import argparse
import http.client
import json
import math
import platform
import sys
import threading
import time
from urllib.parse import urlparse


def nearest_rank(sorted_ms: list[float], pct: float) -> float:
    rank = math.ceil(pct * len(sorted_ms))
    return sorted_ms[max(rank, 1) - 1]


def worker(host: str, port: int, paths: list[str], count: int, warmup: int,
           out: list[tuple[float, int]], errors: list[str]) -> None:
    conn = http.client.HTTPConnection(host, port, timeout=30)
    try:
        for i in range(warmup + count):
            path = paths[i % len(paths)]
            started = time.perf_counter()
            conn.request("GET", path)
            response = conn.getresponse()
            response.read()
            elapsed_ms = (time.perf_counter() - started) * 1000.0
            if i >= warmup:
                out.append((elapsed_ms, response.status))
                if response.status != 200:
                    errors.append(f"{path} -> {response.status}")
    finally:
        conn.close()


def one_run(base: str, kind: str, ids: int, users: int, requests: int, warmup: int) -> dict:
    parsed = urlparse(base)
    host, port = parsed.hostname, parsed.port or 80
    paths = [f"/v1/documents/{kind}/doc-{n:03d}" for n in range(1, ids + 1)]
    results: list[list[tuple[float, int]]] = [[] for _ in range(users)]
    errors: list[str] = []
    threads = [
        threading.Thread(target=worker,
                         args=(host, port, paths[u % len(paths):] + paths[:u % len(paths)],
                               requests, warmup, results[u], errors))
        for u in range(users)
    ]
    started = time.perf_counter()
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    wall_s = time.perf_counter() - started
    samples = sorted(ms for user in results for ms, _ in user)
    return {
        "users": users,
        "requests": len(samples),
        "warmup_per_user": warmup,
        "wall_s": round(wall_s, 3),
        "throughput_rps": round(len(samples) / wall_s, 1) if wall_s > 0 else None,
        "min_ms": round(samples[0], 2),
        "p50_ms": round(nearest_rank(samples, 0.50), 2),
        "p95_ms": round(nearest_rank(samples, 0.95), 2),
        "p99_ms": round(nearest_rank(samples, 0.99), 2),
        "max_ms": round(samples[-1], 2),
        "non_200": len(errors),
        "first_errors": errors[:5],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", default="http://127.0.0.1:8790")
    parser.add_argument("--kind", default="bench")
    parser.add_argument("--ids", type=int, default=100, help="documents doc-001..doc-N to cycle")
    parser.add_argument("--users", type=int, default=1)
    parser.add_argument("--requests", type=int, default=1000, help="recorded requests per user")
    parser.add_argument("--warmup", type=int, default=100, help="unrecorded requests per user")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--label", default="warm", help="warm or cold, printed with results")
    args = parser.parse_args()

    print(json.dumps({
        "label": args.label, "base": args.base, "kind": args.kind, "ids": args.ids,
        "users": args.users, "requests_per_user": args.requests, "warmup_per_user": args.warmup,
        "runs": args.runs, "python": platform.python_version(), "platform": platform.platform(),
    }))
    failed = False
    p95s = []
    for run in range(1, args.runs + 1):
        result = one_run(args.base, args.kind, args.ids, args.users, args.requests, args.warmup)
        result["run"] = run
        print(json.dumps(result))
        p95s.append(result["p95_ms"])
        failed = failed or result["non_200"] > 0
    print(json.dumps({"summary": args.label, "users": args.users, "p95_ms_per_run": p95s,
                      "p95_ms_min": min(p95s), "p95_ms_max": max(p95s)}))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
