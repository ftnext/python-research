import argparse
import importlib
import os
from pathlib import Path
import sys

import pytest


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("package", choices=("orjson", "jiter_orjson_poc"))
    parser.add_argument("source", type=Path)
    args = parser.parse_args()

    package = importlib.import_module(args.package)
    sys.modules["orjson"] = package
    print(f"Python {sys.version}", flush=True)
    print(f"import orjson bound to {package.__name__} {package.__version__}", flush=True)
    report = Path.cwd() / f"{args.package}.xml"
    os.chdir(args.source)
    return pytest.main([
        "test",
        "--deselect=test/test_reentrant.py::test_reentrant",
        "--tb=short", "-ra", f"--junitxml={report}",
    ])


if __name__ == "__main__":
    raise SystemExit(main())
