# Configuration

The Runtime reads its settings from environment variables. It listens on `0.0.0.0:8080`
(`127.0.0.1:3000` in a debug build).

## Secrets as files

Every secret setting `X` can instead be given as `X_FILE`, the path of a file holding the value,
as Docker and Kubernetes secrets and vault agents (OpenBao, Vault, Infisical) provide them.
Trailing newlines are removed. Setting both forms, or a file the Runtime cannot read, stops the
Runtime at start and names the setting.

| Setting | What it holds |
|---|---|
| `DECISION_LOG__TOKEN` | the decision-log token Studio issued |
| `RELEASE_ZIP_PASSWORD` | the password of zipped releases |
| `PROVIDER__CONNECTION_STRING` | the Azure Storage connection string |
| `PROVIDER__BASE64_CONTENTS` | the Google Cloud credentials, base64 |
| `HTTP_SSL__KEY`, `HTTP_SSL__CERT` | the Runtime's own TLS key and certificate, base64 |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN` | S3 and MinIO credentials |
| `AZURE_CLIENT_SECRET` | the Azure service principal's secret |
| `DONKA_SECRET_<NAME>` | a connector secret ([connectors](connectors.md)) |

With Docker secrets, for example:

```yaml
services:
  runtime:
    environment:
      DECISION_LOG__TOKEN_FILE: /run/secrets/decision_log_token
    secrets: [decision_log_token]
secrets:
  decision_log_token:
    file: ./secrets/decision_log_token
```

On Kubernetes, mount the secret as a volume and point `X_FILE` at the file.

## Batch evaluation

`POST /api/projects/{project}/evaluate-batch/{key}` accepts an ordered `inputs` array of
`{ "input": ..., "reference": "..." }` items. `reference` is optional; when omitted, the
`X-Donka-Reference` request header is used. Each input is evaluated and logged independently;
the response preserves its position and includes
the shared `batchId` plus a `decisionId` for each logged item. A failed item does not prevent
later inputs from running. The endpoint uses the same project access token and charges the
configured Runtime rate limit once per input.

```bash
BATCH_EVALUATION__MAX_INPUTS=100 # maximum inputs accepted in one request
```

The default maximum is 100. Requests with no inputs or more than this limit receive `400`.

## Release storage

Where the Runtime finds published releases. Donka Studio publishes each environment's releases
under a prefix (`staging/`, `production/`): point each Runtime at its environment's prefix.

### Signed artifacts

Studio can sign each artifact with the installation's Ed25519 key; the signature travels
inside the artifact (`.config/signature.json`). Give the Runtime the public keys and it
refuses an artifact that is unsigned, altered, or signed by another key, keeps serving the
last valid one, and logs why:

```bash
ARTIFACT__PUBLIC_KEY=2026-01=<base64 public key>
# During a rotation, while artifacts signed with the previous key are still served:
ARTIFACT__PUBLIC_KEY_PREVIOUS=2025-06=<base64 public key>
```

Each value is `keyId=<base64 public key>` (the `_FILE` form works too). Without a key the
Runtime serves artifacts as before and says so at start, so existing installations upgrade
in order: configure the keys, then let Studio sign.

### AWS

In case your deployment supports IAM, most of the environment variables below are __optional__.

```bash
PROVIDER__TYPE=S3
PROVIDER__BUCKET=bucket
PROVIDER__REGION=us-east-1 # Optional in case of IAM
AWS_ACCESS_KEY_ID=<aws-access-key-id> # Optional in case of IAM
AWS_SECRET_ACCESS_KEY=<aws-secret-access-key> # Optional in case of IAM
```

### Azure

```bash
PROVIDER__TYPE=AzureStorage
PROVIDER__CONNECTION_STRING=<connection-string>
PROVIDER__CONTAINER=<container-name>
```

### Google Cloud

```bash
PROVIDER__TYPE=GCS
PROVIDER__BUCKET=<bucket-name>
PROVIDER__BASE64_CONTENTS=<base64-credential-contents>
```

`PROVIDER__ENDPOINT` points at another address for the storage API, such as the
[fake-gcs-server](https://github.com/fsouza/fake-gcs-server) emulator; without
`PROVIDER__BASE64_CONTENTS`, the requests are then sent unsigned.

### FileSystem
```bash
PROVIDER__TYPE=Filesystem
```

### FileSystem Zip
For FileSystem type, all project zips should be in ./data folder.
You can build your own image bundled with rules by doing docker build from our image and adding layer that adds ./data folder
```bash
PROVIDER__TYPE=Zip
```

### Studio's release folder

When Studio and the Runtime run on one server, they can share a disk volume instead of an S3
store. Studio publishes to it (`DONKA_STORAGE_URL=file:///var/lib/donka/releases`), one file per
project under each environment's folder; point the Runtime at its environment's folder and turn
on `WATCH`:

```bash
PROVIDER__TYPE=Zip
PROVIDER__ROOT_DIR=/var/lib/donka/releases/staging
PROVIDER__WATCH=true          # reload changed files every POLL_INTERVAL (5 s by default)
```

With `WATCH`, a new deployment is served without a restart, a project whose file disappears is
no longer served, and a file that is not a valid artifact is skipped (and logged) while the
others keep serving. Hidden files and files still being written are ignored. Mount the volume
read-only in the Runtime.

### MinIO
```bash
PROVIDER__TYPE=S3
PROVIDER__REGION=us-east-1
PROVIDER__BUCKET=bucket
PROVIDER__FORCE_PATH_STYLE=true
PROVIDER__ENDPOINT=http://localhost:9000
PROVIDER__PREFIX=folder/
AWS_ACCESS_KEY_ID=
AWS_SECRET_ACCESS_KEY=
```

## Access tokens

Evaluate and rules requests send the token in the `X-Access-Token` header. A release artifact
lists the tokens it accepts in `.config/project.json`:

- `accessTokenHashes` (format version 2, written by Donka Studio): the lowercase hex SHA-256 of
  each token, with the environment it was issued for. Tokens never appear in the artifact. An
  artifact deployed to an environment (`environment.key`) only accepts that environment's
  tokens, so a staging token is refused by production.
- `accessTokens` (version 1): plain tokens, still accepted so older artifacts keep working.

The artifact format is documented in Studio: `youmssi/donka`, `docs/artifact-format.md`.

## Rate limits

Each access token may make a set number of requests per window; past that, the Runtime answers
`429 Too Many Requests` with `Retry-After` (whole seconds) before evaluating anything. Off unless
`RATE_LIMIT__REQUESTS` is set.

```bash
RATE_LIMIT__REQUESTS=600     # requests per token per window
RATE_LIMIT__WINDOW=60000     # the window, in milliseconds (default one minute)
```

- **What counts**: every call under `/api/projects/{project}/…` and `/api/rules/{project}…` made
  with a token the project accepts. `/health`, `/ready`, `/version`, `/api/health`, `/api/version` and the API docs never count.
- **Per token**: each token has its own allowance; a project that accepts calls without a token
  shares one allowance among them. A wrong token gets its usual `401` and uses nothing.
- **Bursts**: a whole window's allowance may arrive at once; after that, requests come back
  steadily (one every `WINDOW / REQUESTS`).
- **Answer**: on `/api/projects` the body is `{ "message": … }`; on `/api/rules` it is
  `{ "code": "rateLimit.exceeded", "retryAfter": <seconds> }`.
- **Per instance**: each Runtime counts on its own, so behind a load balancer with three
  instances a token may make up to three times the limit in total.

## Other features

- Connectors (outside calls from a decision): [connectors.md](connectors.md)
- Decision log (records sent to Studio): [decision-log.md](decision-log.md)
- Releases that take effect on a date: [effective-dates.md](effective-dates.md)
- Rules OpenAPI and type resolution: [rules-openapi.md](rules-openapi.md)
