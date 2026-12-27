# jiterでorjsonのPython APIを試作する

[jiter #387でのメンテナーの回答](https://github.com/pydantic/jiter/issues/387#issuecomment-8100917343)では、Pydanticがjiterの主な利用者で、orjsonへのAPI互換性はjiter本体のスコープ外との見解が示された。ここでは、jiterのRustクレートを使い、orjson 3.13.0を直接利用するコード向けの互換レイヤーをPyO3で試作する。[前回の比較](../orjson-compat/README.md)と同じ上流テストで、テストのimport先だけを差し替える。

## 結果

| import先 | Passed | Failed | Errors | Skipped | Deselected |
| --- | ---: | ---: | ---: | ---: | ---: |
| orjson 3.13.0（ベースライン） | 1630 | 0 | 0 | 14 | 1 |
| jiter-orjson-poc 0.1.0（jiter 0.21.0） | 1630 | 0 | 0 | 14 | 1 |

新規の作業ディレクトリと仮想環境でwheelをビルド・インストールし、実行した。JUnit XMLで、レビュー修正後も、選択された全1644件のテストIDと結果（スキップ理由を含む）がベースラインと一致することを確認した。pytestの実行時間はベースラインが7.68秒、レビュー修正後のPoCが31.99秒だった（性能ベンチマークではない）。

## 実装の分担

- **jiter 0.21.0**: 読み込みは通常、`PythonParse` でPythonオブジェクトに変換する。jiterの既定の深さ上限（200）に達した入力と、orjsonの数値範囲の検査が必要な入力には、同じクレートの `Jiter` トークンAPIを使う。互換レイヤーが明示的なスタックで配列と辞書を組み立て、深さを1024に制限する。数値は辞書に格納する前に検査するので、同じキーで上書きされる値のオーバーフローも検出する。書き出しは `JsonWriter` に値・キー・区切り・エスケープ・インデントを任せる。
- **互換レイヤー**: `str`、`bytes`、`bytearray`、連続した `memoryview` の受け取り、例外、整数と浮動小数点数の範囲、`OPT_*`、`default=`、`Fragment`、日時・UUID・dataclass・Enum・オプション指定時のNumPyを扱う。Python側で型ごとの規則を適用し、PyO3側で正規化済みの値をwriterに渡す。非文字列の辞書キーは変換後に同じ文字列になることがあるため、辞書でなくキーと値の列で渡す。NumPyのfloat16/float32はwriterの `write_f32` を使う。`Fragment` はorjson同様に内容をJSONとして検証せずに挿入する。
- **名前**: 配布名は `jiter-orjson-poc`、import名は `jiter_orjson_poc`。本物のorjsonと同居できるよう `orjson` パッケージはインストールしない。関数と公開型の `__module__` のみ `orjson` に合わせる（例: `repr(Fragment(...))`）。テストランナーは別プロセスで候補モジュールを `sys.modules["orjson"]` に割り当てるだけで、テストやAPIは書き換えない。

orjsonやmeteorjsonを呼び出すフォールバックはない。互換性の確認対象は実行したテストに限る。テストにないエラーメッセージ（一般の構文エラーはjiter由来）、型の細部、複数バージョンのPython・OS上の動作、性能やセキュリティは未検証。配布・本番利用を想定したものではない。

## 再現手順

Linux x86_64、Rust 1.100.0、CPython 3.12.16、uv 0.13.15、maturin 1.17.1で検証。Rust依存は `Cargo.lock` で固定する。

このディレクトリへの絶対パスを指定し、空の作業ディレクトリで以下を実行する。アーカイブ、仮想環境、wheel、ビルド成果物、テスト結果はそこに置く。

```sh
poc=/path/to/python-research/jiter-orjson-poc
curl -fsSLo orjson-3.13.0.tar.gz \
  https://files.pythonhosted.org/packages/f2/72/380b97dc45bd162d23afe5194721ef678d9eac7cfaa549fe2873f7f0a518/orjson-3.13.0.tar.gz
curl -fsSLo orjson-tag-3.13.0.tar.gz \
  https://codeload.github.com/ijl/orjson/tar.gz/refs/tags/3.13.0
sha256sum -c - <<'SHA256'
d1de5eb04485110c5da4c657e49168995d55e076b1ce60f1a042e254f4186c4f  orjson-3.13.0.tar.gz
f2f65003c330507d8ade0fbfffbb30767833a7c9394ab6386eab4aac80bbaba0  orjson-tag-3.13.0.tar.gz
SHA256
```

両方のハッシュが `OK` であることを確認する。sdistのテスト・pytest設定と、Gitタグのフィクスチャを組み合わせる。

```sh
tar -xzf orjson-3.13.0.tar.gz orjson-3.13.0/test orjson-3.13.0/pyproject.toml
tar -xzf orjson-tag-3.13.0.tar.gz orjson-3.13.0/data
uv venv --python 3.12.16
uv pip install --python .venv/bin/python --only-binary :all: \
  maturin==1.17.1 orjson==3.13.0 \
  faker==40.69.0 iniconfig==2.3.1 numpy==2.5.5 packaging==26.4 \
  pendulum==3.3.0 pluggy==1.7.0 psutil==7.2.2 pygments==2.21.0 pytest==9.2.0 \
  python-dateutil==2.9.0.post0 pytz==2026.6 six==1.17.0 tzdata==2026.6

work=$PWD
(
  cd "$poc"
  "$work/.venv/bin/maturin" build --locked --release --interpreter "$work/.venv/bin/python" \
    --out "$work/wheels" --target-dir "$work/target"
)
uv pip install --python .venv/bin/python wheels/jiter_orjson_poc-0.1.0-*.whl

.venv/bin/python -m pytest -q "$poc/tests"
unset ORJSON_RUNNER_MEMORY_GIB
.venv/bin/python "$poc/run_upstream.py" orjson orjson-3.13.0
.venv/bin/python "$poc/run_upstream.py" jiter_orjson_poc orjson-3.13.0
```

`pandas` はインストールしない。前回と同じく両方で `test_reentrant` を明示的に除外する。実行結果はパッケージ名別のJUnit XMLに記録される。大きなJSONを作成するテストがあるため、メモリに余裕がある環境で実行する。
