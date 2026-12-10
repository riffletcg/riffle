# Security

Riffle is several programs: a command line and data platform that collects public card data and
builds signed data releases, a service with accounts, a website, collectors on Cloudflare Workers,
an iPhone and iPad app, an Android app, and a desktop companion. Some of them hold what people
keep, and all of them read input someone else wrote. If you find a way to make any of them do
harm, I want to hear about it privately first.

## Reporting a vulnerability

Report it at <https://github.com/riffletcg/riffle/security/advisories/new>. That opens a private
advisory through GitHub's private vulnerability reporting, which only you and I can see. Please
don't open a public issue for a security problem.

Say what you found, how to reproduce it, and what it lets someone do. I'll answer within a week,
say whether I agree it's a vulnerability, and tell you when a fix ships. Credit in the fix's
changelog entry is yours if you want it.

I'll publish the advisory when the fix ships, and no later than 90 days after your report, unless
we agree on another date. Please keep the problem private until then.

## What Riffle promises, and where to test it

- **The service.** People sign in with passkeys or with links sent by email. Every area's tables
  have Postgres row-level security switched on and forced, so a request reaches only the rows its
  account may read, and a test fails if a table or a serving role can get around it
  (`service/crates/app/tests/service/isolation.rs`). Erasing an account removes it from every
  area in one transaction, whole or not at all, and a log of erasures kept outside the database
  lets the same rows be erased again from a database restored from an older backup.
- **Sync.** A device encrypts a person's private rows before it sends them. The service stores and
  relays the sealed rows without being able to read them: it sees which row changed and when, not
  what the row holds (`core/contracts/sync/`).
- **Data releases.** Every release's manifest and checksums, and the index that lists releases,
  are signed by Riffle's release workflow with Sigstore, and `riffle release read` refuses a
  release whose signatures, digests, or index don't check out (`docs/how-to/verify-a-release.md`).
- **The apps.** The iPhone and iPad app has no code that can open a network connection, and a
  check of every built app (`ios/scripts/check-no-network.sh`) fails if one appears. The Android
  app asks for the camera and no network permission.
- **The desktop companion.** Signed out, which is the only way it runs for now, it keeps a person's
  games in memory and saves none of them. The one request it makes is to GitHub's release page for
  a newer version, carrying nothing of the person's, and it installs an update only after checking
  its signature.

A way around any of these is a vulnerability. So are:

- Input that makes any part of Riffle write outside its own folders, run a command, or leak a
  secret: a crafted file (a ManaBox export, a deck list, a game log), a page or feed from a
  source, or a request to the service.
- Reading, changing, or deleting another person's data through the service or the website.
- A dependency with a known vulnerability that Riffle's use of it exposes.
- Any part of Riffle sending data somewhere its documentation doesn't say it does.

Out of scope: problems in the sources Riffle reads, and attacks that need access to your machine,
your device, or the database's password.

## Supported versions

Fixes go to `main` and to the newest tagged release.

Renovate watches every lock file, `uv.lock`, `Cargo.lock`, the `pnpm-lock.yaml` files, the fuzz
targets' `Cargo.lock` files, the Android app's Gradle files, and the iPhone app's Swift packages,
along with the pinned GitHub Actions and container images. It opens a pull request as soon as a
dependency has an advisory. Every pull request also runs GitHub's dependency review, which fails on
a dependency with a known vulnerability, and the parsers of untrusted input are fuzzed on every
pull request that touches them and for hours each week.
