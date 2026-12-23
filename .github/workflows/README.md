# workflows

- `ci.yml`: format, lint and tests on Linux and Windows for every pull request. On `main`, `release.yml` runs it first.
- `release.yml`: builds the packages, and on `main` publishes them as an update.
