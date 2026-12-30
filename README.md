# chapeleira

![chapeleira logo](logo.jpg)

> "Os Pixies são rebeldes com causa."
> — Renata Ventura, *A Comissão Chapeleira*

Deterministic layer: verification, guardrails, hints, docs.

Book 2 of *A Arma Escarlate* by Renata Ventura. The Comissão Chapeleira
invades Rio to uniformize behavior. The Pixies fight it with ethics and
rebellion. The guardrails fight slop the same way.

## Setup

```bash
mise install   # installs the pinned tools and the secret-scan Git hook
```

The secret check is shared by every repo of the org: [how it works](https://github.com/Xbuka/quilombo/blob/main/docs/secrets.md).

## The program

The binary is `pixies`. `mise run install` builds it into `~/.local/bin` and runs `pixies install-user`.

`hkit` stays as a temporary alias for callers and hooks that still use the old name (ADR-015). Crate names, `HKIT_*` variables, `.storage/hkit` and `hkit-*` plugins keep their names for now.

## Apps (the Pixies)

- **capi** — guardrails. The moral boundary.
- **viny** — hints. The questioning suggestion.
- **caimana** — verify. Cross-environment verification.
- **índio** — docs. The generated knowledge of the codebase.

## Status

Work in progress. Vision and naming documented in the agent-harness repo.

Release candidates (`-rc.N` tags) are published as pre-releases and are never marked as
the latest release.

## License

Licensed under [Apache-2.0](LICENSE). Redistributions must keep the [NOTICE](NOTICE) credit. `logo.jpg` is not covered.
