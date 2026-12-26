![Donka Runtime](.github/assets/banner.svg)

<h1 align="center">Donka Runtime</h1>

<p align="center">
    Serve released decisions over REST, hot-reloaded from release storage
</p>

<p align="center">
    <a href="https://github.com/youmssi/donka-runtime/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/youmssi/donka-runtime/ci.yml?branch=develop&label=CI" alt="CI"/></a>
    <a href="https://github.com/youmssi/donka-runtime/releases/latest"><img src="https://img.shields.io/github/v/release/youmssi/donka-runtime?label=release" alt="Latest release"/></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/youmssi/donka-runtime"><img src="https://api.securityscorecards.dev/projects/github.com/youmssi/donka-runtime/badge" alt="OpenSSF Scorecard"/></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/youmssi/donka-runtime" alt="License"/></a>
    <img src="https://img.shields.io/badge/rust-stable-b7410e?logo=rust&logoColor=white" alt="Rust stable"/>
    <img src="https://img.shields.io/badge/zen--engine-2.1.6-1d4f91" alt="zen-engine 2.1.6"/>
    <a href="Dockerfile"><img src="https://img.shields.io/badge/docker-image-2496ed?logo=docker&logoColor=white" alt="Docker image"/></a>
    <a href="https://github.com/youmssi/donka"><img src="https://img.shields.io/badge/part%20of-Donka-1d4f91" alt="Part of Donka"/></a>
</p>

<p align="center">
    <a href="https://github.com/youmssi/donka-docs">Documentation</a> ·
    <a href="docs/configuration.md">Configuration</a> ·
    <a href="docs/connectors.md">Connectors</a> ·
    <a href="docs/decision-log.md">Decision log</a> ·
    <a href="docs/contracts.md">Input contracts</a> ·
    <a href="docs/effective-dates.md">Effective dates</a> ·
    <a href="docs/rules-openapi.md">Rules OpenAPI</a> ·
    <a href="CONTRIBUTING.md">Contributing</a> ·
    <a href="SECURITY.md">Security</a>
</p>

## Introduction

Donka Runtime is the decision service your systems call. It loads released rule sets from
storage (S3 or MinIO, Azure Blob, Google Cloud Storage or a local folder), picks up a new
release or a rollback the moment it appears, and evaluates each request with the
[ZEN engine](https://github.com/gorules/zen): JSON in, a decision out, over REST.

It runs on its own: no UI, no database, one small container, and it keeps answering with the
releases it holds when nothing else is reachable. It is part of
[Donka](https://github.com/youmssi/donka), the business rules management system, where
[Donka Studio](https://github.com/youmssi/donka) authors and approves the releases the Runtime
serves.

## Features

- **Hot reload**: picks up a new release (or a rollback) from S3, MinIO, Azure Blob, GCS or local
  files without a restart
- **Per-environment tokens**: callers send `X-Access-Token`; only hashes are in the release, and a
  staging token is refused by production
- **Connectors**: decisions call credit bureaus, KYC or AML providers, with timeouts, retries, a
  circuit breaker and secrets kept in the environment
- **Decision log**: every evaluation goes to Studio in the background, for search, explanation
  and replay, without slowing the answer
- **Rate limits**: a per-token request limit, answered with `429` and `Retry-After`; health is
  never limited
- **Traces on demand**: `trace: true` shows how each node reached its result
- **Rules OpenAPI**: one OpenAPI document per project, with schemas derived from the rules
- **Production-ready**: graceful shutdown, health and version endpoints, one small container

## How the Runtime fits

The Runtime is the only Donka service on the path of a request. Studio publishes releases ahead
of time and reads the decision log afterwards; neither step waits on the other.

```mermaid
flowchart LR
    systems["Your systems<br/>core system, apps, Fieldkit"] -- "evaluate<br/>X-Access-Token" --> runtime
    subgraph runtime["Donka Runtime · this repository"]
        api["REST API<br/>Axum"] --> engine["ZEN engine"]
        engine --> connectors["Connectors"]
    end
    store[("Release storage<br/>S3 · MinIO · Azure · GCS · folder")] -- "load and hot reload" --> runtime
    studio["Donka Studio"] -- "signed releases" --> store
    connectors -- "HTTPS, allowed hosts only" --> outside["Outside services<br/>bureau, KYC, AML"]
    runtime -- "decision log, in the background" --> studio
    style runtime fill:#e8eef7,stroke:#1d4f91,stroke-width:2px
```

## Stack

| Part | Technology |
| --- | --- |
| Service | Rust (stable), Axum 0.8, Tokio, rustls |
| Rules engine | [ZEN engine](https://github.com/gorules/zen) 2.1.6, the same version as Studio |
| Release storage | AWS SDK for S3 (and MinIO), Azure Blob Storage, Google Cloud Storage, a local folder, zipped releases |
| Release signatures | Ed25519 |
| Connectors | reqwest over rustls, with timeouts, retries and a circuit breaker |
| API documentation | utoipa (OpenAPI) and Swagger UI |
| Observability | tracing (JSON logs), OpenTelemetry over OTLP |
| Image | One container, signed with cosign, with an SBOM and provenance |
| Tests | cargo test, with MinIO, Azurite and a fake GCS server in Docker |

## Quick start

Each release is published as a signed image, `ghcr.io/youmssi/donka-runtime`, with an SBOM and
a provenance attestation (`edge` follows `develop`). The publishing workflow scans the built
image and stops on fixable high or critical findings. Verify it with the public key `cosign.pub`
from this repository, without network access to a transparency log:

```bash
cosign verify --key cosign.pub --insecure-ignore-tlog ghcr.io/youmssi/donka-runtime:latest
```

Run it against a MinIO bucket that Studio publishes the `staging` environment to (or build it
yourself with `docker build -t donka-runtime .`):

```bash
docker run --rm -p 8080:8080 \
  -e PROVIDER__TYPE=S3 -e PROVIDER__BUCKET=donka-releases -e PROVIDER__REGION=us-east-1 \
  -e PROVIDER__ENDPOINT=http://minio:9000 -e PROVIDER__FORCE_PATH_STYLE=true \
  -e PROVIDER__PREFIX=staging/ \
  -e AWS_ACCESS_KEY_ID=... -e AWS_SECRET_ACCESS_KEY=... \
  ghcr.io/youmssi/donka-runtime:latest
```

Then ask for a decision with a token issued in Studio (**Environments → Runtime tokens**):

```bash
curl -s -X POST localhost:8080/api/projects/credit-pme/evaluate/eligibility \
  -H "X-Access-Token: $DONKA_RUNTIME_TOKEN" -H 'content-type: application/json' \
  -H 'X-Donka-Reference: APP-2026-0042' \
  -d '{ "context": { "applicant": { "monthlyIncome": 450000 } } }'
```

| Endpoint                                     | What it does                                   |
| -------------------------------------------- | ---------------------------------------------- |
| `POST /api/projects/{project}/evaluate/{key}` | Evaluate a decision (`context`, `trace`)      |
| `POST /api/rules/{project}/evaluate/{path}`   | Evaluate a rule by path                       |
| `GET /api/rules/{project}`                    | OpenAPI document of the project's rules       |
| `GET /api/projects/{project}/entrypoints`     | The decisions a project exposes               |
| `GET /health`, `GET /ready`, `GET /version`   | Liveness, readiness and version (all Donka services answer these) |
| `GET /api/health`, `GET /api/version`         | Health and version, as before                 |
| `GET /api/docs`                               | Interactive API documentation                 |

Every storage provider, token rule and setting is in [docs/configuration.md](docs/configuration.md).

Every answer carries an `X-Request-Id` header: the caller's when it is letters, digits, `-` and
`_` (64 at most), a new one otherwise. Error bodies keep their `code` and also carry `message`
and `requestId`, and each request writes one JSON log line with its route, status, duration,
request reference and decision id. This follows the service standard shared by Studio,
Fieldkit and the CLI. A request that stops unexpectedly still gets an answer: `500` with the code
`evaluate.failed` for an evaluation, which the decision log records, or `internal` for anything
else, never a closed connection.

## Documentation

| Page                                           | What it covers                                                  |
| ---------------------------------------------- | --------------------------------------------------------------- |
| [docs/configuration.md](docs/configuration.md) | Release storage, listening address, access tokens, rate limits  |
| [docs/connectors.md](docs/connectors.md)       | Connector nodes, secrets, timeouts, retries, circuit breaker    |
| [docs/decision-log.md](docs/decision-log.md)   | The feed to Studio, references, batching, retries, shutdown     |
| [docs/contracts.md](docs/contracts.md)         | Input contracts: the `400` naming the field a request gets wrong |
| [docs/effective-dates.md](docs/effective-dates.md) | Releases that take effect on a date, and what is served before it |
| [docs/rules-openapi.md](docs/rules-openapi.md) | Rules OpenAPI, TypeScript type resolution, build caching        |
| [Artifact format](https://github.com/youmssi/donka/blob/develop/docs/artifact-format.md) | What Studio publishes (`.config/project.json`) |
| [DONKA.md](DONKA.md)                           | What this fork changes from upstream                            |
| [SECURITY.md](SECURITY.md)                     | How to report a vulnerability privately                         |

The product documentation, for the teams that integrate and run Donka (installation, the decision
API, connectors and core banking, operations, security answers), is built for each release from
these pages in [donka-docs](https://github.com/youmssi/donka-docs).

## Contributing

Read [AGENTS.md](AGENTS.md) and [CONTRIBUTING.md](CONTRIBUTING.md) first. Stories live in the
[Studio backlog](https://github.com/youmssi/donka/tree/develop/docs/backlog); each one gets a
`dnk-<n>-<slug>` branch, squash-merged into `develop`.

```bash
cargo fmt --all --check
cargo clippy --all-targets
node scripts/check-links.mjs  # every relative link and heading of the Markdown pages
cargo test                    # tests/it needs Docker (MinIO, Azurite, fake GCS)
cargo test -p donka-connectors
```

## License

MIT, see [LICENSE](LICENSE). Donka Runtime is a fork of
[gorules/agent-public](https://github.com/gorules/agent-public); the original copyright notice
is kept.
