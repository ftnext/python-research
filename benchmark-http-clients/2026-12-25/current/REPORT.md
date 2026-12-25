# Async HTTP client benchmark

Python 3.13.7; Linux-6.8.0-1060-aws-x86_64-with-glibc2.35; 10 server workers; HTTP/1.1 over localhost.

5 rounds, 1000 serial requests, 100 concurrent requests × 10 batches per case.

Each cell is the median of per-round mean times; brackets show the minimum–maximum of those means. Ratio = reuse / no reuse; below 1 is faster.

## Parallel (ms/batch)

| Client | No reuse | Reuse | Ratio | Per-round ratio range |
|---|---:|---:|---:|---:|
| httpx | 91.41 [85.29–108.66] | 545.84 [541.08–566.44] | 5.97 | 5.06–6.35 |
| httpxyz | 103.11 [100.44–109.94] | 130.38 [129.26–165.15] | 1.26 | 1.25–1.50 |
| httpx2 | 61.25 [54.00–63.53] | 38.16 [36.71–49.71] | 0.62 | 0.60–0.81 |
| niquests-10 | 83.10 [77.27–91.60] | 39.90 [33.01–49.30] | 0.48 | 0.43–0.59 |
| niquests-100 | 62.27 [58.53–73.04] | 35.62 [31.89–39.84] | 0.57 | 0.47–0.62 |
| aiohttp | 17.46 [16.81–17.78] | 7.24 [6.74–7.43] | 0.41 | 0.38–0.43 |

## Serial (ms/request)

| Client | No reuse | Reuse | Ratio | Per-round ratio range |
|---|---:|---:|---:|---:|
| httpx | 1.54 [1.35–1.65] | 0.75 [0.74–0.93] | 0.49 | 0.45–0.60 |
| httpxyz | 1.40 [1.35–1.53] | 0.68 [0.66–0.73] | 0.48 | 0.43–0.53 |
| httpx2 | 1.03 [0.98–1.21] | 0.33 [0.29–0.44] | 0.32 | 0.28–0.38 |
| niquests-10 | 1.17 [1.09–1.42] | 0.58 [0.56–0.76] | 0.50 | 0.44–0.57 |
| niquests-100 | 1.12 [1.06–1.22] | 0.54 [0.42–0.56] | 0.48 | 0.38–0.50 |
| aiohttp | 0.35 [0.32–0.37] | 0.13 [0.10–0.13] | 0.36 | 0.29–0.39 |

## Versions

| Package | Version |
|---|---|
| aiohappyeyeballs | 2.7.1 |
| aiohttp | 3.14.5 |
| aiosignal | 1.4.0 |
| anyio | 4.16.0 |
| attrs | 26.1.0 |
| certifi | 2026.11.20 |
| charset-normalizer | 3.5.3 |
| frozenlist | 1.8.0 |
| h11 | 0.16.0 |
| httpcore | 1.0.9 |
| httpcore2 | 2.18.2 |
| httpcorexyz | 1.2.1 |
| httpx | 0.29.0 |
| httpx2 | 2.18.2 |
| httpxyz | 0.42.1 |
| idna | 3.22 |
| jh2 | 5.0.15 |
| multidict | 7.3.0 |
| niquests | 3.21.6 |
| propcache | 0.5.4 |
| qh3 | 2.1.2 |
| truststore | 0.10.5 |
| typing_extensions | 4.16.0 |
| urllib3-future | 2.25.912 |
| wassima | 2.1.5 |
| yarl | 1.25.1 |

## Method

- One client/session per measurement, reused across all requests/batches.
- Warmup uses a separate client. First measured connections/batches are included.
- Every response is checked for HTTP 200 and the complete expected body.
- HTTPX-family clients use explicit Limits(), or zero keep-alive retention.
- aiohttp uses force_close; Niquests uses Connection: close to disable reuse.
- Niquests uses AsyncSession, multiplexed=False, HTTP/2 and HTTP/3 disabled.
- niquests-10 and niquests-100 specify pool_maxsize; other settings are defaults.
- A separate five-request check verifies one vs five TCP connections for every client.
- Cases are shuffled each round using the recorded seed. No CPU pinning.
- Batch timings are not individual-request latency. Results apply to this local workload.
- Raw timings and environment are saved alongside this report.
