# Policies that take effect on a date

A bank publishes a credit policy effective from a set instant: the rules change at midnight on
the first of the month, not when someone happens to deploy. Donka Studio publishes such a
release as soon as it is approved, and the artifact says when it takes effect. The Runtime
loads it, keeps serving what it already holds, and switches at the instant.

The switch needs nothing from Studio. A Studio outage, a network partition or an object store
that stops answering cannot delay a policy taking effect, because the Runtime already holds
everything it needs.

## What the artifact says

`.config/project.json` carries one additive field inside `release`:

```json
{
  "version": "2",
  "release": {
    "id": "…",
    "version": "1.4.0",
    "name": "Q1 limits",
    "status": "published",
    "effectiveAt": "2027-01-01T00:00:00+01:00"
  }
}
```

`effectiveAt` is an RFC 3339 instant. It carries its own offset, so the bank writes the time in
the zone its policy is published in and the Runtime compares in UTC — a time zone is the
writer's concern, never the reader's.

A release with no `effectiveAt` is in force as soon as it is loaded, which is every artifact
written before this field existed. A value the Runtime cannot read is ignored with a warning,
so a malformed date never silently delays a policy.

## When the switch happens

On the first refresh after the instant. A release is live within one `POLL_INTERVAL` of
the time set — five seconds by default. There are no timers to drift apart on a cluster and
nothing to re-arm after a restart: every instance reaches the same conclusion from its own
clock, so they agree without talking to each other.

A provider that never re-reads its store (a local directory, an unwatched zip) still keeps the
appointment: while it holds a release waiting for its instant, it runs the same tick and applies
it when due.

Run the Runtime's clock against the same time source as the rest of the installation. An
instance whose clock is minutes fast applies a policy minutes early.

## Before the instant

A release waiting for its instant is loaded but not served. What is live stays live and answers
every request until the switch.

**A Runtime that holds only a release not yet in force serves nothing for that project**: its
decisions answer exactly as they do for a project it has never heard of, and the reason is in
the log at start. This is the case of a new instance, or one brought up after the old one died.
A policy the bank said is not yet in force must never decide a real case, and an instance that
applied it early would be the failure this feature exists to prevent — so it refuses rather than
guesses.

If that matters for availability, deploy the release that is live now without a date, and
schedule the next one once the instance is up.

## Changing or cancelling a schedule

Publishing another release for the same project and environment replaces what is waiting: the
last schedule published is the one that counts.

Cancelling is a deployment of the release that is live now, with no date in it. The Runtime's
next refresh sees it, drops what it was holding, and nothing switches.

Removing a project's artifact removes what it was waiting for as well.

## What the log says

| Message | When |
|---|---|
| `Release loaded; it takes effect later.` | an artifact with a future `effectiveAt` is read, with the instant |
| `Scheduled release is now in force.` | the instant passed and the release went live |

Studio shows the same schedule on the environment, and audits it when it is set, cancelled and
applied.
