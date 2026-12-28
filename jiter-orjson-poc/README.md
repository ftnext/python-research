# jiterでorjsonのPython APIを試作する

[jiter #387でのメンテナーの回答](https://github.com/pydantic/jiter/issues/387#issuecomment-8100917343)では、Pydanticがjiterの主な利用者で、orjsonへのAPI互換性はjiter本体のスコープ外との見解が示された。ここでは、jiterのRustクレートを使い、orjson 3.13.0を直接利用するコード向けの互換レイヤーをPyO3で試作する。[前回の比較](../orjson-compat/README.md)と同じ上流テストで、テストのimport先だけを差し替える。

## 結果

| import先 | Passed | Failed | Errors | Skipped | Deselected |
| --- | ---: | ---: | ---: | ---: | ---: |
| orjson 3.13.0（ベースライン） | 1630 | 0 | 0 | 14 | 1 |
| jiter-orjson-poc 0.1.0（jiter 0.21.0） | 1630 | 0 | 0 | 14 | 1 |

JUnit XMLで、Rust移行の前後とも、選択された全1644件のテストIDと結果（スキップ理由を含む）がベースラインと一致した。段階1では基本型の書き出し、段階2では読み込みと公開例外をRustへ移した。

### Rust移行・段階1の計測

| 計測 | orjson 3.13.0 | 移行前のPoC（`50abcde`） | 段階1のPoC |
| --- | ---: | ---: | ---: |
| 上流のpytestスイート（プロファイラなし、1回） | 17.04秒 | 32.83秒 | 18.74秒 |
| 辞書1,000個のリストを `dumps` | 56.69 / 60.86 µs | 2,256.38 µs | 204.35 µs |
| dataclass 1,000個のリストを `dumps` | 135.71 / 135.35 µs | 5,303.55 µs | 4,868.88 µs |

下記の環境でリリースビルドのwheelを使用。マイクロベンチマークは `timeit` で各条件80回の呼び出しを7セット測り、セットごとの所要時間の中央値を80で割った。orjsonの2つの値は、移行前・移行後それぞれのPoCと同じ回で測った値。入力は辞書 `{"id": i, "active": i % 2 == 0, "tags": ["red", "blue"], "name": "東京"}`、または `id=i`・`updated` が固定のUTC日時（2026-12-27 01:02:03）・`tags=["東京"]` のdataclassを、`i=0..999` で並べたリスト。それぞれ orjson と同じバイト列が返ることを確認した。辞書の書き出しは約11倍速くなったが、dataclassの正規化はPython側に残っている。

### Rust移行・段階2の計測

| 計測 | orjson 3.13.0 | 段階1のPoC（`b3f07f0`） | 段階2のPoC |
| --- | ---: | ---: | ---: |
| 上流のpytestスイート（プロファイラなし、各1回） | 8.61秒 | 16.10秒 | 12.70秒 |
| 辞書1,000個のJSONを `loads`（63,391バイト） | 227.70 / 215.31 µs | 1,708.29 µs | 398.64 µs |
| 同じ辞書で長い数字を文字列に含むJSONを `loads`（93,391バイト） | 274.59 / 240.92 µs | 543.39 µs | 433.47 µs |
| 20桁の整数1,000個のJSONを `loads`（21,001バイト） | 20.03 / 18.48 µs | 213.25 µs | 200.23 µs |

入力は段階1と同じ辞書のリストをorjsonで書き出したバイト列、各辞書の `name` に引用符・21桁の数字・バックスラッシュ・`e400` を含めたバイト列、または `12345678901234567890` を1,000個並べたJSON配列。リリースビルドで `timeit` の250回の呼び出しを各7セット測り、所要時間の中央値を250で割った。orjsonの値は段階1・段階2と同じ回でそれぞれ測定した。3入力でorjsonとの結果の一致を確認した。最初の辞書入力では約4.3倍速くなった一方、20桁の整数ではスキャンが早く終わり、引き続きトークンごとの範囲検査が必要なので、改善は小さかった。

## 実装の分担

- **jiter 0.21.0**: 読み込みは通常、`PythonParse` でPythonオブジェクトに変換する。jiterの既定の深さ上限（200）に達した入力と、orjsonの数値範囲の検査が必要な入力には、同じクレートの `Jiter` トークンAPIを使う。互換レイヤーが明示的なスタックで配列と辞書を組み立て、深さを1024に制限する。数値は辞書に格納する前に検査するので、同じキーで上書きされる値のオーバーフローも検出する。書き出しは `JsonWriter` に値・キー・区切り・エスケープ・インデントを任せる。
- **互換レイヤー（書き出し）**: Python側で `option` を検証し、Rust側で `None`・真偽値・整数・浮動小数点数・文字列・リスト・タプル・辞書を元のPythonオブジェクトから直接writerに書く。対応するサブクラスの扱い、整数の範囲、基本型の辞書キー変換とソートもRust側で処理する。非文字列の辞書キーは変換後に同じ文字列になることがあるため、キーと値の組を列として扱う。日時・UUID・dataclass・Enum・オプション指定時のNumPy、`default=`、`Fragment` は引き続きPython側で正規化し、同じwriterで書く。NumPyのfloat16/float32はwriterの `write_f32` を使う。`Fragment` はorjson同様に内容をJSONとして検証せずに挿入する。
- **互換レイヤー（読み込みと例外）**: Rust側で `str`、`bytes`、`bytearray`、C連続の `memoryview` を受け取り、UTF-8を検証する。数値範囲を検査する経路の判定は、エスケープを考慮してJSON文字列内を飛ばすRustの事前スキャンで行う。構文エラー時はバイト位置を文字位置へ変換する。`JSONDecodeError` はRust側で標準 `json.JSONDecodeError` のサブクラスを作り、そのコンストラクタを使う。`JSONEncodeError` は組み込み `TypeError` の別名としてRustから公開する。Python側は `loads` と例外型を再エクスポートするだけ。
- **名前**: 配布名は `jiter-orjson-poc`、import名は `jiter_orjson_poc`。本物のorjsonと同居できるよう `orjson` パッケージはインストールしない。関数と公開型の `__module__` のみ `orjson` に合わせる（例: `repr(Fragment(...))`）。テストランナーは別プロセスで候補モジュールを `sys.modules["orjson"]` に割り当てるだけで、テストやAPIは書き換えない。

orjsonやmeteorjsonを呼び出すフォールバックはない。互換性と性能の確認対象は実行したテスト・計測に限る。テストにないエラーメッセージ（一般の構文エラーはjiter由来）、型の細部、複数バージョンのPython・OS上の動作、セキュリティは未検証。配布・本番利用を想定したものではない。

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
