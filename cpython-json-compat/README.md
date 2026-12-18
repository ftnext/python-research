# CPythonのjsonテストでjiterの互換性を調べる

実験日: 2026-12-18

## 結論

**CPythonの `json` テストは、import先をjiter 0.20.1または0.21.0に替えるだけでは1件も実行できなかった。** 両方ともパッケージの初期化で `json.JSONDecodeError` が参照され、テストの収集前に止まる。jiter自体のimportは成功した。

きっかけは、jiterのPythonガイドの “`jiter.loads` is another name for `from_json`, for code written against the standard library's `json` module.” という記載（[v0.20.1](https://github.com/pydantic/jiter/blob/v0.20.1/docs/python/index.md#L40-L41)、[v0.21.0](https://github.com/pydantic/jiter/blob/v0.21.0/docs/python/index.md#L40-L41)）。次の文は `json.loads` が `str` も受け取ることを明記している。別名の追加はAPI互換の保証ではない。

## 結果

比較対象は[CPython v3.12.16の `Lib/test/test_json`](https://github.com/python/cpython/tree/v3.12.16/Lib/test/test_json)。[前回のorjson比較](../orjson-compat/README.md)と同じLinux x86_64 / CPython 3.12.16を利用し、unittestで実行した。

| 実験 | Passed | Failed | Errors | Skipped | 未実行 |
| --- | ---: | ---: | ---: | ---: | --- |
| 標準 `json`（ベースライン） | 166 | 0 | 0 | 0 | 対象外14 |
| importのみ → jiter 0.20.1 | 0 | 0 | 1（初期化） | 0 | テスト未収集 |
| importのみ → jiter 0.21.0 | 0 | 0 | 1（初期化） | 0 | テスト未収集 |
| 診断用差し替え → jiter 0.20.1 | 14 | 29 | 104 | 0 | 対象外14 + doctest/CLI 19 |
| 診断用差し替え → jiter 0.21.0 | 14 | 29 | 104 | 0 | 対象外14 + doctest/CLI 19 |

- **importのみ:** `json` にjiterの公開属性だけを再エクスポートする。CPythonのテストは `import_fresh_module('json', ...)` を使って `cjson`（Cアクセラレータあり）と `pyjson`（なし）をロードし直すため、`sys.modules` への代入だけでは標準ライブラリに戻ってしまう。ここではimportフックを使い、再ロード時もjiterの公開属性だけが見えるようにした。属性・引数・例外型の補完なし。初期化で停止するので、表のエラーはテストケース単位ではない。
- **診断用差し替え:** 標準 `json` で収集してから、`CTest` / `PyTest` の `json`・`loads`・`dumps` をjiterに差し替え、`self.JSONDecodeError` もjiterを参照させる。欠けた属性や引数は補わない。これは収集を通すための別実験で、importのみの成功数ではない。両クラスとそのテスト名は残るが、実装はいずれも同じjiter。標準ライブラリのdoctest 4件と `python -m json.tool` のCLIテスト15件はこの別実験の対象外。
- **収集できた実行で共通の対象外:** クラッシュ・過大サイズ周辺の回帰ケースを名前で除外した（14件）。脆弱性の再現・評価はしない。診断用の147件に限れば、対応する標準 `json` の147件は全件pass。

### テストモジュール別

**Passed / Failed / Errors / Skipped** の順。`—` は診断の対象外。importのみの場合はどのモジュールのテストも未収集。

| テストモジュール | 標準 `json` | jiter 0.20.1 診断 | jiter 0.21.0 診断 |
| --- | ---: | ---: | ---: |
| `__init__.py` | 4/0/0/0 | 0/0/4/0 | 0/0/4/0 |
| `test_decode.py` | 32/0/0/0 | 2/2/28/0 | 2/2/28/0 |
| `test_default.py` | 4/0/0/0 | 0/2/2/0 | 0/2/2/0 |
| `test_dump.py` | 11/0/0/0 | 0/3/8/0 | 0/3/8/0 |
| `test_encode_basestring_ascii.py` | 6/0/0/0 | 0/2/4/0 | 0/2/4/0 |
| `test_enum.py` | 12/0/0/0 | 4/8/0/0 | 4/8/0/0 |
| `test_fail.py` | 14/0/0/0 | 2/2/10/0 | 2/2/10/0 |
| `test_float.py` | 8/0/0/0 | 2/2/4/0 | 2/2/4/0 |
| `test_indent.py` | 4/0/0/0 | 0/2/2/0 | 0/2/2/0 |
| `test_pass1.py` | 2/0/0/0 | 0/0/2/0 | 0/0/2/0 |
| `test_pass2.py` | 2/0/0/0 | 0/0/2/0 | 0/0/2/0 |
| `test_pass3.py` | 2/0/0/0 | 0/0/2/0 | 0/0/2/0 |
| `test_recursion.py` | 6/0/0/0 | 0/0/6/0 | 0/0/6/0 |
| `test_scanstring.py` | 6/0/0/0 | 0/0/6/0 | 0/0/6/0 |
| `test_separators.py` | 4/0/0/0 | 2/0/2/0 | 2/0/2/0 |
| `test_speedups.py` | 6/0/0/0 | 0/0/6/0 | 0/0/6/0 |
| `test_tool.py` | 15/0/0/0 | — | — |
| `test_unicode.py` | 24/0/0/0 | 2/6/16/0 | 2/6/16/0 |
| `doctest` | 4/0/0/0 | — | — |

原因の分類とバージョン間の比較は[失敗の考察](failures.md)を参照。

## 再現手順

同じ空の作業ディレクトリで、以下のブロックを順に実行する。uv 0.13.15を使用。CPythonのソースタグ `v3.12.16` が指すコミットは `2c2462afc5d978d31f3d073001fc202d269917ff`。各jiterのwheel以外にPythonパッケージの追加依存はない。

```sh
curl -fSL -o cpython-v3.12.16.tar.gz https://codeload.github.com/python/cpython/tar.gz/refs/tags/v3.12.16
printf '%s\n' 'e0fac3812252d674de7d82d206d2205297f6da97702a3db5715d1f91f1217264  cpython-v3.12.16.tar.gz' | sha256sum -c -
```

ハッシュが `OK` であることを確認して展開する。`Lib/test` はテスト本体と `test.support` の提供に使い、`json` 本体は実行環境の標準ライブラリを使う。

```sh
tar -xzf cpython-v3.12.16.tar.gz cpython-3.12.16/Lib/test
uv venv --python 3.12.16 .venv-0201
uv venv --python 3.12.16 .venv-0210
uv pip install --python .venv-0201/bin/python --only-binary :all: jiter==0.20.1
uv pip install --python .venv-0210/bin/python --only-binary :all: jiter==0.21.0
```

以下を実行すると、ローカルに実行用スクリプトと各実験のログが生成される。診断用の差し替えを適用するのは `probe` のみ。

```sh
cat > run.py <<'PY'
import importlib.abc
import importlib.util
import sys
import traceback
import unittest
from pathlib import Path

import json


sys.path.insert(0, str(Path("cpython-3.12.16/Lib").resolve()))
mode = sys.argv[1]
if mode != "stdlib":
    import jiter

    print(f"jiter {jiter.__version__}", flush=True)
else:
    print(f"stdlib {sys.version.split()[0]}", flush=True)

if mode == "strict":
    class Alias(importlib.abc.MetaPathFinder, importlib.abc.Loader):
        def find_spec(self, fullname, path=None, target=None):
            if fullname == "json":
                return importlib.util.spec_from_loader(fullname, self)

        def exec_module(self, module):
            for name in jiter.__all__:
                setattr(module, name, getattr(jiter, name))

    sys.modules.pop("json", None)
    sys.meta_path.insert(0, Alias())

from test import test_json


def cases(suite):
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            yield from cases(test)
        else:
            yield test


def hazard(test):
    return test.id().rsplit(".", 1)[-1] in {
        "test_encode_mutated", "test_highly_nested_objects_decoding",
        "test_highly_nested_objects_encoding", "test_endless_recursion",
        "test_make_encoder", "test_bad_str_encoder", "test_bad_markers_argument_to_encoder",
        "test_overflow",
    }


class MissingDecodeError:
    def __get__(self, instance, owner):
        return jiter.JSONDecodeError


class Result(unittest.TextTestResult):
    def __init__(self, *args):
        super().__init__(*args)
        self.rows = []

    def addSuccess(self, test):
        self.rows.append((test.id(), "passed", ""))
        super().addSuccess(test)

    def addSkip(self, test, reason):
        self.rows.append((test.id(), "skipped", reason))
        super().addSkip(test, reason)

    def addFailure(self, test, err):
        self.rows.append((test.id(), "failure", "".join(traceback.format_exception_only(*err[:2])).strip()))
        super().addFailure(test, err)

    def addError(self, test, err):
        self.rows.append((test.id(), "error", "".join(traceback.format_exception_only(*err[:2])).strip()))
        super().addError(test, err)


suite = list(cases(unittest.defaultTestLoader.loadTestsFromModule(test_json)))
selected = [t for t in suite if not hazard(t)]
print(f"collected={len(suite)} deselected={len(suite) - len(selected)}", flush=True)
if mode == "probe":
    selected = [t for t in selected if isinstance(t, (test_json.PyTest, test_json.CTest))]
    for cls in (test_json.PyTest, test_json.CTest):
        cls.json = jiter
        cls.loads = staticmethod(jiter.loads)
        cls.dumps = staticmethod(jiter.dumps)
        cls.JSONDecodeError = MissingDecodeError()

print(f"selected={len(selected)}", flush=True)
result = unittest.TextTestRunner(verbosity=2, resultclass=Result).run(unittest.TestSuite(selected))
with open(sys.argv[2], "w", encoding="utf-8") as output:
    json.dump(result.rows, output, indent=2)
raise SystemExit(not result.wasSuccessful())
PY

(
  ulimit -c 0
  run() {
    status=0
    ".venv-$1/bin/python" run.py "$2" "$3.json" > "$3.log" 2>&1 || status=$?
    printf '%s: exit=%s\n' "$3" "$status"
    tail -n 8 "$3.log"
  }
  run 0201 stdlib stdlib
  run 0201 strict strict-0201
  run 0210 strict strict-0210
  run 0201 probe probe-0201
  run 0210 probe probe-0210
)
```

`*.log` がunittestの出力または初期化エラー。標準実行と診断用の `*.json` には、テストID・結果・例外メッセージが1件ずつ記録される。importのみの2回は初期化エラーで終了するため、対応するJSONファイルは生成されない。
