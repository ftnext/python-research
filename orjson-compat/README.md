# orjsonの直接依存: importだけでmeteorjson・jiterに移行できるか

実験日: 2026-12-17

## 結論

**import先を替えただけでorjsonの上流テストを全件パスした候補はなかった。**
meteorjson 3.13.0の失敗は名前の違いを検査する3件だけだった。一方、jiter 0.20.1には `loads` と `dumps` の両方があるものの、引数、例外、出力が異なり、一般にimportだけでは置き換えられない。[jiterの失敗の考察](jiter-0.20.1-failures.md)を参照。

[Trail of Bitsの告知](https://blog.trailofbits.com/2026/12/10/unpatched-critical-vulnerabilities-in-orjson/)と[移行先を整理した記事](https://nikkie-ftnext.hatenablog.com/entry/orjson-vulnerabilities-replace-stdlib-json-pydantic-core-or-meteorjson)が実験の背景。meteorjsonは2027-05-31までのセキュリティ保守が案内された暫定候補である。ここでは直接依存のAPI互換性を比較した。脆弱性の再現・修正、性能、間接依存向けのmeteorjsonの `orjson` extraは検証していない。

## 実験結果

| import先 | Passed | Failed | Errors | Skipped | Deselected | 終了コード |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| orjson 3.13.0 | 1630 | 0 | 0 | 14 | 1 | 0 |
| meteorjson 3.13.0 | 1627 | 3 | 0 | 14 | 1 | 1 |
| jiter 0.20.1 | 489 | 787 | 2 | 14 | 1 | 1 |

- meteorjsonの3件: `test_dumps_module_str` と `test_loads_module_str` は `.__module__ == "orjson"` を、`test_fragment_repr` は `repr()` の接頭辞 `<orjson.Fragment object at ` を期待していた。実際はどちらもパッケージ名が `meteorjson` になる。エクスポート名・`loads` と `dumps` のシグネチャは一致したが、両ライブラリの `JSONDecodeError` は別クラスなので、呼び出し側と捕捉側のimportは一緒に替える。
- jiterパッケージ自体はimportできた。2 errorsは `JSONDecodeError` のないjiterを参照したファイル単位の収集エラー。ベースラインでその2ファイルの計354件はjiterでは未収集で、787 failedには含まれない。
- 14 skippedの内訳は、Python 3.15を要する8件、pandas未導入の2件、バッファ入力対応による分岐2件、上流で明示的にskipのNumPyケース1件、巨大バッファ用環境変数の未設定1件。これとは別に、再入性のストレス回帰テスト1件を全候補で対象外にした。

### ファイル別

各セルは **Passed / Failed / Errors / Skipped**。対象外は `—`。

| ファイル | orjson | meteorjson | jiter |
|---|---:|---:|---:|
| `test_api.py` | 34/0/0/0 | 32/2/0/0 | 10/24/0/0 |
| `test_append_newline.py` | 5/0/0/0 | 5/0/0/0 | 0/5/0/0 |
| `test_buffer.py` | 0/0/0/1 | 0/0/0/1 | 0/0/0/1 |
| `test_canonical.py` | 3/0/0/0 | 3/0/0/0 | 3/0/0/0 |
| `test_circular.py` | 7/0/0/0 | 7/0/0/0 | 0/7/0/0 |
| `test_dataclass.py` | 19/0/0/0 | 19/0/0/0 | 11/8/0/0 |
| `test_datetime.py` | 53/0/0/0 | 53/0/0/0 | 23/30/0/0 |
| `test_default.py` | 24/0/0/0 | 24/0/0/0 | 0/24/0/0 |
| `test_dict.py` | 20/0/0/0 | 20/0/0/0 | 15/5/0/0 |
| `test_enum.py` | 13/0/0/0 | 13/0/0/0 | 10/3/0/0 |
| `test_error.py` | 16/0/0/0 | 16/0/0/0 | 0/16/0/0 |
| `test_escape.py` | 30/0/0/0 | 30/0/0/0 | 30/0/0/0 |
| `test_fake.py` | 1/0/0/0 | 1/0/0/0 | 1/0/0/0 |
| `test_fixture.py` | 5/0/0/0 | 5/0/0/0 | 0/5/0/0 |
| `test_fragment.py` | 334/0/0/1 | 333/1/0/1 | 0/334/0/1 |
| `test_frozendict.py` | 0/0/0/7 | 0/0/0/7 | 0/0/0/7 |
| `test_indent.py` | 11/0/0/0 | 11/0/0/0 | 0/11/0/0 |
| `test_issue221.py` | 2/0/0/0 | 2/0/0/0 | 0/2/0/0 |
| `test_issue331.py` | 6/0/0/0 | 6/0/0/0 | 3/3/0/0 |
| `test_jsonchecker.py` | 36/0/0/0 | 36/0/0/0 | 0/0/1/0 |
| `test_memory.py` | 11/0/0/1 | 11/0/0/1 | 3/8/0/1 |
| `test_non_str_keys.py` | 31/0/0/0 | 31/0/0/0 | 4/27/0/0 |
| `test_numpy.py` | 106/0/0/1 | 106/0/0/1 | 0/106/0/1 |
| `test_parsing.py` | 318/0/0/0 | 318/0/0/0 | 0/0/1/0 |
| `test_recursion.py` | 379/0/0/0 | 379/0/0/0 | 297/82/0/0 |
| `test_reentrant.py` | — | — | — |
| `test_roundtrip.py` | 27/0/0/0 | 27/0/0/0 | 0/27/0/0 |
| `test_sort_keys.py` | 4/0/0/0 | 4/0/0/0 | 0/4/0/0 |
| `test_subclass.py` | 17/0/0/1 | 17/0/0/1 | 5/12/0/1 |
| `test_transform.py` | 17/0/0/0 | 17/0/0/0 | 11/6/0/0 |
| `test_type.py` | 91/0/0/2 | 91/0/0/2 | 55/36/0/2 |
| `test_typeddict.py` | 1/0/0/0 | 1/0/0/0 | 1/0/0/0 |
| `test_uuid.py` | 9/0/0/0 | 9/0/0/0 | 7/2/0/0 |

## 再現手順

実験環境はLinux x86_64、uv 0.13.15、CPython 3.12.16、pytest 9.2.0。orjsonとmeteorjsonは実験時点のPyPI最新版、jiterは0.20.1を指定した。jiter 0.20.1はPython 3.11以上を要する。

以下のブロックは同じ空の作業ディレクトリで順に実行する。リポジトリ内にスクリプトやログを用意する必要はない。旧バージョンのベースラインはローカルで信頼できる上流フィクスチャだけに使う。

### 1. 上流テストとフィクスチャを取得

テストとpytest設定はPyPIのsdistから、sdistにない `data/`（406ファイル）は[Gitタグ `3.13.0`](https://github.com/ijl/orjson/tree/3.13.0)（`bd00937c5c46ab20eb5d7fe1cfc034b906c4578f`）から取得する。両アーカイブのテスト・ヘルパーのPythonソース35ファイルは実験時にバイト単位で一致を確認した。

```sh
curl -fSL -o orjson-3.13.0.tar.gz \
  https://files.pythonhosted.org/packages/f2/72/380b97dc45bd162d23afe5194721ef678d9eac7cfaa549fe2873f7f0a518/orjson-3.13.0.tar.gz
curl -fSL -o orjson-tag-3.13.0.tar.gz \
  https://codeload.github.com/ijl/orjson/tar.gz/refs/tags/3.13.0
sha256sum -c - <<'SHA256'
d1de5eb04485110c5da4c657e49168995d55e076b1ce60f1a042e254f4186c4f  orjson-3.13.0.tar.gz
f2f65003c330507d8ade0fbfffbb30767833a7c9394ab6386eab4aac80bbaba0  orjson-tag-3.13.0.tar.gz
SHA256
```

両方のハッシュが `OK` であることを確認して展開する。

```sh
tar -xzf orjson-3.13.0.tar.gz orjson-3.13.0/test orjson-3.13.0/pyproject.toml
tar -xzf orjson-tag-3.13.0.tar.gz orjson-3.13.0/data
```

### 2. 依存関係を固定して環境を作る

比較対象3パッケージとテスト依存・推移依存を合わせ、実験環境と同じ16パッケージをwheelから入れる。`pandas` は入れない。

```sh
uv venv --python 3.12.16
uv pip install --python .venv/bin/python --only-binary :all: \
  orjson==3.13.0 meteorjson==3.13.0 jiter==0.20.1 \
  faker==40.69.0 iniconfig==2.3.1 numpy==2.5.5 packaging==26.4 \
  pendulum==3.3.0 pluggy==1.7.0 psutil==7.2.2 pygments==2.21.0 pytest==9.2.0 \
  python-dateutil==2.9.0.post0 pytz==2026.6 six==1.17.0 tzdata==2026.6
```

### 3. import先だけを替えてpytestを実行

3候補を別々のプロセスで動かす。`sys.modules["orjson"]` に候補のモジュールそのものを入れることで、テスト内の `import orjson` がそのモジュールを参照する。公開属性の補完、引数変換、パッケージ名の書き換えはしない。`--continue-on-collection-errors` は、jiterで収集できなかった2ファイル以外も計測するために指定する。

```sh
(
  ulimit -c 0
  unset ORJSON_RUNNER_MEMORY_GIB
  for pkg in orjson meteorjson jiter; do
    status=0
    .venv/bin/python - "$pkg" > "$pkg.log" 2>&1 <<'PY' || status=$?
import importlib
import os
import sys

import pytest

package = importlib.import_module(sys.argv[1])
sys.modules["orjson"] = package
print(f"Python {sys.version}", flush=True)
print(f"import orjson bound to {package.__name__} {package.__version__}", flush=True)
os.chdir("orjson-3.13.0")
raise SystemExit(pytest.main([
    "test",
    "--deselect=test/test_reentrant.py::test_reentrant",
    "--continue-on-collection-errors",
    "--tb=short",
    "-ra",
    f"--junitxml=../{package.__name__}.xml",
]))
PY
    printf '\npytest exit: %s\n' "$status" >> "$pkg.log"
    printf '\n%s\n' "$pkg"
    tail -n 4 "$pkg.log"
  done
)
```

`orjson.log` / `meteorjson.log` / `jiter.log` にpytestの出力、同名の `.xml` にJUnit XMLが残る。収集エラーはXML内でモジュール単位の `<error>` になり、未収集のテスト単位の記録はない。
