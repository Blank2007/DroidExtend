#!/usr/bin/env python3
"""Alias entry point for the Stage-0 P0 baseline runner.

The implementation lives in tools/bench/run_p0.py; this thin wrapper lets the
runner be invoked as either tools/bench/p0.py or tools/bench/run_p0.py with
identical arguments and behavior.
"""
from __future__ import annotations

import os
import sys

BENCH_DIR = os.path.dirname(os.path.abspath(__file__))
if BENCH_DIR not in sys.path:
    sys.path.insert(0, BENCH_DIR)

import run_p0  # noqa: E402


if __name__ == "__main__":
    rc = run_p0.main(sys.argv[1:])
    try:
        sys.stdout.flush()
        sys.stderr.flush()
    except Exception:
        pass
    os._exit(rc)
