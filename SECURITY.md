# Security Policy

## Supported Versions

Tegal is in pre-alpha. It is not ready for production use, and security fixes
are applied only to the current development branch.

| Version           | Supported          |
| ----------------- | ------------------ |
| `pre-alpha-0.00.1` | :white_check_mark: |
| Older commits     | :x:                |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities in public issues, pull
requests, or discussions.

Report them privately through GitHub:
[Report a vulnerability](https://github.com/Chyxel/tegal/security/advisories/new)

Please include:

- The affected commit or branch
- Your operating system and CPU architecture
- A minimal `.tgl` program or the steps that reproduce the problem
- What you expected, what happened, and the possible impact

### What we consider a vulnerability

- Safe Tegal code (outside `unsafe`) that compiles and causes memory
  corruption, use-after-free, double free, or out-of-bounds access
- Crafted source files or project configuration that make `tegalc` or Gresik
  execute unintended code or write outside the project
- Flaws in the runtime, or in dependency resolution and lock file handling

Compiler crashes without a security impact, missing features, and memory errors
caused by incorrect `unsafe` or C FFI code can be reported as regular issues.

## What to Expect

This project is maintained on a best-effort basis. We aim to:

- Acknowledge your report within **7 days**
- Share an update at least every **14 days** while we investigate

If we accept the report, we will work on a fix, publish a security advisory
when it is available, and credit you unless you prefer to stay anonymous.

If we decline it, we will explain why.

Please give us reasonable time to fix the problem before disclosing it
publicly.