#!/usr/bin/env python3
"""A stand-in for yomiyasu's check script used by the tests.

`verify --final <file>` succeeds when the fake claude left a record of exactly
that file in $YOMIYASU_STATE_DIR, and prints the same machine-readable line as yomiyasu.
"""
import os
import sys

args = sys.argv[1:]
if args[:2] != ["verify", "--final"]:
    sys.exit(f"unsupported arguments: {args}")
final = open(args[2]).read()
try:
    record = open(os.path.join(os.environ["YOMIYASU_STATE_DIR"], "fake-record")).read()
except FileNotFoundError:
    record = None
if record == final:
    print("fake verify: the record matches the final text")
    print("yomiyasu-check: executed via=verify fake")
    sys.exit(0)
print("fake verify: no record of this final text")
print("yomiyasu-check: not_run reason=no_record")
sys.exit(1)
