# 2026-12-25（JST） HTTPクライアントのベンチマーク

[2026-11-25の測定](../2026-11-25/)と同じコード・設定で、PyPIの最新安定版を測定しました。Ubuntu 22.04.5（x86_64、8 vCPU）、Python 3.13.7で、localhostのHTTP/1.1サーバーを10ワーカーで起動しています。[測定に使ったフォークのリビジョン](https://github.com/ftnext/gfx-benchmark-python-httpx-vs-aiohttp/tree/09606418cf8d8f45968b20e5a6d03dd783109b1e)

各ラウンドで条件の順番を変え、各条件の直列1,000件と100件並列×10バッチを5ラウンドずつ測定しました。値は各ラウンドの平均の中央値です。倍率は再利用あり÷なしで、1未満なら再利用ありが速いことを示します。別途、クライアントごとに5件を直列で送信し、再利用なしでは5接続、ありでは1接続であることを確認しました。

**HTTPX2 2.18.2（httpcore2 2.18.2）では、この条件で接続再利用による並列リクエストの遅延は再現しませんでした。** 前回のHTTPX2 2.16.2では並列の中央値が再利用なし69.56 ms／あり114.76 ms（1.65倍）でしたが、今回は61.25 ms／38.16 ms（0.62倍）でした。今回の5ラウンドすべてで再利用ありが速く、直列でも前回の1.08 ms／0.51 msから今回は1.03 ms／0.33 msになりました。

[httpcore2 2.17.0の変更履歴](https://github.com/pydantic/httpx2/blob/v2.18.2/src/httpcore2/CHANGELOG.md#2170-november-30th-2026)には、HTTP/1.1のアイドル接続を毎リクエストですべてポーリングする代わりに、再利用時に切断を確認するようにした変更（[#1352](https://github.com/pydantic/httpx2/pull/1352)）が記載されています。今回の結果はこの変更と整合しますが、前回値は別日の記録で、依存関係もまとめて更新しているため、個別の変更の寄与は測定していません。

## 並列リクエスト

所要時間は100件をまとめた1バッチあたりのミリ秒です。

| 2026-12-25時点のクライアント | 再利用なし | 再利用あり | 倍率 | 2026-11-25の倍率 |
| --- | ---: | ---: | ---: | ---: |
| HTTPX 0.29.0 | 91.41 | 545.84 | 5.97 | 5.61 |
| HTTPXYZ 0.42.1 | 103.11 | 130.38 | 1.26 | 1.28 |
| HTTPX2 2.18.2 | 61.25 | 38.16 | 0.62 | 1.65 |
| Niquests 3.21.6（プール10） | 83.10 | 39.90 | 0.48 | 0.60 |
| Niquests 3.21.6（プール100） | 62.27 | 35.62 | 0.57 | 0.74 |
| aiohttp 3.14.5 | 17.46 | 7.24 | 0.41 | 0.43 |

## 直列リクエスト

所要時間は1リクエストあたりのミリ秒です。

| 2026-12-25時点のクライアント | 再利用なし | 再利用あり | 倍率 | 2026-11-25の倍率 |
| --- | ---: | ---: | ---: | ---: |
| HTTPX 0.29.0 | 1.54 | 0.75 | 0.49 | 0.51 |
| HTTPXYZ 0.42.1 | 1.40 | 0.68 | 0.48 | 0.50 |
| HTTPX2 2.18.2 | 1.03 | 0.33 | 0.32 | 0.47 |
| Niquests 3.21.6（プール10） | 1.17 | 0.58 | 0.50 | 0.53 |
| Niquests 3.21.6（プール100） | 1.12 | 0.54 | 0.48 | 0.52 |
| aiohttp 3.14.5 | 0.35 | 0.13 | 0.36 | 0.35 |

## レポートと測定データ

| 依存セット | 並列・直列の詳細 | 生データ | 実行環境 | 接続チェック |
| --- | --- | --- | --- | --- |
| PyPI最新安定版 | [レポート](current/REPORT.md) | [計測値](current/measurements.json) | [環境・バージョン](current/environment.json) | [接続数](current/connection-check.json) |

## 再現手順

`python-research` のルートで実行します。出力ディレクトリには空または新規作成できる名前を指定します。

```sh
report_dir="$(pwd)/benchmark-http-clients/2026-12-25"
git clone https://github.com/ftnext/gfx-benchmark-python-httpx-vs-aiohttp.git
cd gfx-benchmark-python-httpx-vs-aiohttp
git checkout --detach 09606418cf8d8f45968b20e5a6d03dd783109b1e
uv venv --python 3.13.7 .venv
uv pip sync --python .venv/bin/python --default-index https://pypi.org/simple "$report_dir/current/requirements.lock.txt"
.venv/bin/python -u benchmark.py --workers 10 --output results-current-rerun
```

測定コードと[依存ロック](current/requirements.lock.txt)のSHA-256、実際の測定コマンドは [provenance.json](provenance.json) に記録しています。
