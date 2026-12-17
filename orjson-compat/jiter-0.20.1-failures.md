# jiter 0.20.1: orjsonの上流テストで失敗した理由

実験日: 2026-12-17

[実験条件・再現手順](README.md)。orjson 3.13.0のテストのimport先だけをjiter 0.20.1に替えると、489 passed、787 failed、14 skipped、1 deselected、2 collection errorsとなった。**これはorjsonとの互換性の測定であって、jiter自身のテスト結果でも、787個の独立した不具合の報告でもない。**

## APIは似ているが同じではない

[jiter 0.20.1のリリースノート](https://github.com/pydantic/jiter/releases/tag/v0.20.1)には、`loads`、シリアライザー `to_json`、その別名 `dumps` の追加が載っている。実際に `jiter.loads is jiter.from_json`、`jiter.dumps is jiter.to_json` はどちらも真だった。読み取り専用ではなく、通常のJSON値は書き込みもできる。

| 操作 | orjson 3.13.0 | jiter 0.20.1 |
| --- | --- | --- |
| 読み込み | `loads(obj, /)`。 `str` / `bytes` / `bytearray` / `memoryview` | `loads(json_data, /, *, allow_inf_nan=True, cache_mode=…, partial_mode=…, catch_duplicate_keys=False, float_mode=…)`。 `bytes` |
| 書き込み | `dumps(obj, /, default=None, option=None)` | `dumps(value, /, *, indent=None, allow_inf_nan=True, fallback=None)` |
| 不正JSONの例外 | `orjson.JSONDecodeError`（`json.JSONDecodeError` のサブクラス） | `ValueError` |
| 型・オプション | `Fragment`、`OPT_*`、`JSONEncodeError`（`TypeError` の別名）あり | いずれもエクスポートされない。未対応オブジェクトのエンコードで `TypeError` が発生する例は確認した |

## 収集エラー: 2ファイル

`test_jsonchecker.py` と `test_parsing.py` は、テストクラスの定義時にヘルパーのデフォルト引数 `exc=orjson.JSONDecodeError` を評価する。jiterのimportそのものは成功するが、その属性がないため両ファイルとも `AttributeError` で止まった。orjsonで実行できた36件と318件、計354件は未収集であり、次の787件に含まれない。

## 実行後の失敗: 787件

JUnit XMLの `<failure>` から、各テストで最初に観測された原因を1つ割り当てた。例えば `OPT_SORT_KEYS` がなく評価が止まったテストからは、キーの並び順の違いまでは分からない。

| 種別 | 最初に観測された原因 | 件数 | 代表例 |
| --- | --- | ---: | --- |
| 公開APIの欠落 | `Fragment` がない | 333 | `test_fragment_fragment_eq` |
| 公開APIの欠落 | `OPT_*` がない | 167 | `OPT_SERIALIZE_NUMPY` 102件、`OPT_NON_STR_KEYS` 20件、`OPT_INDENT_2` 17件など |
| 公開APIの欠落 | `JSONEncodeError` がない | 71 | `test_option_not_int` |
| 公開APIの欠落 | `JSONDecodeError` がない | 29 | `test_loads_trailing_invalid`。収集エラー2件とは別 |
| 呼び出し契約 | `loads` の入力型が違う | 68 | `str` 64件、`memoryview` 3件、`bytearray` 1件 |
| 呼び出し契約 | `dumps` のキーワード引数が違う | 16 | `default=` 15件、`option=` 1件 |
| イントロスペクション | シグネチャ・モジュール名が違う | 3 | `test_dumps_signature`、`loads` / `dumps` の `.__module__` 比較 |
| 挙動 | 再帰上限が違う | 82 | `test_dumps_recursion_valid_long[100]` などの `RecursionError` 81件、`test_list_max` の `ValueError` 1件 |
| 挙動 | 出力バイト列が違う | 15 | 日時12件、NaN / Infinity 2件、slots付きdataclass 1件 |
| 挙動 | デコード時に別の例外型が発生 | 3 | `test_ascii`、`test_two_byte_bytes`、`test_leading_padding` は期待する型で捕捉できず `ValueError` |
| **合計** | | **787** | |

欠落属性で止まった600件は、同名の属性がないことの確認であって、同じ用途を別のAPIで実現できないという意味ではない。逆に、テストで確認した動作差は名前を合わせるだけでは解消しない。

### 出力・入力の具体例

| 値・操作 | orjson 3.13.0 | jiter 0.20.1 |
| --- | --- | --- |
| 単純なJSON値の `dumps` | UTF-8の `bytes` | 検証例では同じUTF-8の `bytes` |
| `loads("{}")` | `{}` | `TypeError`。 `loads(b"{}")` なら両方で `{}` |
| `loads(b"NaN")` | `JSONDecodeError` | 既定で `nan` |
| `dumps(float("nan"))` | `b"null"` | 既定で `b"NaN"` |
| UTCの日時の `dumps` | `+00:00` | `Z` |
| `dumps(2**70)` | `TypeError` | `b"1180591620717411303424"` |
| slots付きdataclassの上流テスト | `b'{"a":"a","b":1}'` | `b'{"a":"a","b":1,"_c":"c"}'` |

この表には上流テストに加え、実験時の個別API確認も含む。個別確認は787件に加算していない。

## 直接依存の移行で確認すること

1. **`bytes` のデコードと単純なJSON値のエンコードだけなら、jiterを最初の候補にできる。** ただし、呼び出し側が渡す型、不正JSON時の例外処理、非有限数の許容・拒否を確認する。 `allow_inf_nan` があることと、orjsonのように `null` を出力することは別。
2. **orjson固有機能を使うなら、import変更以外も必要。** `default=` / `option=` を使う箇所や、NumPy・日時・dataclass・`Fragment` に依存する箇所を調べる。jiterの `fallback` や `indent` は移行時に検討できる別の引数で、同じ契約を保証するものではない。
3. **出力を比較するテストは用途に合わせる。** JSONの値が等しいだけで十分な場合と、署名・キャッシュキー・スナップショットなどでバイト列が等しい必要がある場合を区別する。後者では日時表記などの差もアプリ側の回帰テストに含める。

直ちに移行できない直接依存にはmeteorjsonという暫定候補もある。jiterを選べるかは、上流テスト全体の通過率ではなく、移行対象の呼び出しが使う契約で判断する。
