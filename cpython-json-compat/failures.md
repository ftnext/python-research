# jiter 0.20.1 / 0.21.0と標準json: 失敗の考察

実験日: 2026-12-18。対象はCPython 3.12.16のテスト。[実験結果と再現手順](README.md)も参照。

## importだけでは収集前に停止

両バージョンとも、[`test_json/__init__.py` の14行目](https://github.com/python/cpython/blob/v3.12.16/Lib/test/test_json/__init__.py#L9-L14)がCアクセラレータと例外クラスをそろえるために `json.JSONDecodeError` を参照する。その属性がjiterに存在しないため、先に右辺の評価で `AttributeError` になる。jiterのパーサーで不正JSONの例外を検証した結果ではなく、テスト基盤の前提となる公開名が一致しないという結果。

## 収集後の診断: 147件中14 passed、29 failed、104 errors

標準 `json` で収集後に、両クラスの同じ参照をjiterに切り替えた。unittestではassertionに失敗すると `failure`、処理されない例外などで止まると `error`。最初に観測された原因をテストIDごとに1つ数えた。**以下の件数は各バージョン別で、2バージョンを合算した数字ではない。**

| 結果 | 最初に観測した原因 | 件数 | 例 |
| --- | --- | ---: | --- |
| error | モジュール属性の欠落 | 42 | `JSONDecodeError` 18、`decoder` 8、`encoder` と `scanner` 各5、`JSONDecoder`・`JSONEncoder`・`dump` 各2 |
| error | キーワード引数の非互換 | 28 | `sort_keys` 10、`ensure_ascii` 6、`parse_float`・`parse_int`・`parse_constant`・`default`・`skipkeys`・`allow_nan` 各2 |
| error | `loads` が `str` を拒否 | 28 | `test_pass1.py` など。jiterの入力はUTF-8の `bytes` |
| error | 循環参照時の例外型の差 | 4 | `test_listrecursion` と `test_dictrecursion` は `ValueError` を期待するが、jiterは `RecursionError` |
| error | `dumps` の結果に対する `.encode()` | 2 | `test_unicode_preservation`。結果はすでに `bytes` |
| failure | `dumps` の結果の直接比較 | 24 | `b'1'` と `'1'` の型の差、空白・非ASCIIのエスケープなども異なる |
| failure | 例外メッセージの不一致 | 4 | `test_non_string_keys_dict` と無効な入力型のテスト。例外が出ること自体は一致 |
| failure | 出力長の不一致 | 1 | `test_large_list` はカンマ後の空白を含む長さを期待し、jiterの出力はコンパクト |
| **合計** | | **133** | |

`PyTest` 由来は 7 passed / 14 failed / 55 errors、`CTest` 由来は 7 passed / 15 failed / 49 errors。テスト名が異なっていても、診断中に別のjiterバックエンドを実行したわけではない。14 passedには、`bytes` でのデコードや浮動小数点の往復だけでなく、両者とも `TypeError` が発生することを確かめるテストも含まれる。したがって、この通過数をアプリケーション全体の移行率とは見なせない。

## 0.20.1と0.21.0の差

**この実験のテストID・結果・記録した例外文はどのケースも一致した。** [0.21.0で追加された `CustomFormat`（#383）](https://github.com/pydantic/jiter/pull/383)はRustの `JsonWriter` 向け。MontyがPythonの `json.dumps` 風の出力を作る用途はあるが、Pythonの `jiter.dumps` に `separators=` や `ensure_ascii=` が追加されたわけではない。両バージョンの[Python API](https://pydantic.dev/docs/jiter/python/api/)で、`dumps` は `to_json` の別名、公開引数は `indent`、`allow_inf_nan`、`fallback`。

標準 `json` から移るなら、`loads/dumps` の名前が同じかではなく、入力と戻り値の型、オプション、例外、出力形式を確認する。特に `loads(str)` や `dumps(...).encode()` は移行時の変更が必要。出力をそのまま比較・保存する場合は、空白やUnicodeの表現も含めて回帰テストにする。この結果はjiter自身の品質や安全性の評価ではない。
