# Back up and restore

A capture cannot be fetched again once its source has replaced it, so the capture store is copied off the machine after every collector's run that kept something. This page says what is copied and when, what you set up once on the machine that collects and once outside it, and how to restore a copy and prove it.

## What is copied, and when

| Job | When | What |
|---|---|---|
| `backup` | after any collector ends well, and after the nightly reading of the second capture | the three capture stores (`captures`, `captures-private`, `captures-owner`), the collectors' saved state (`state`), and the digests (`digests`) |
| `backup-nightly` | 03:40 UTC | everything else in the data directory that cannot be made again, and the folders `also` names |
| `backup-read` | Sunday 05:30 UTC | nothing is copied: each copy reads back one twelfth of its data, a different twelfth each week, so every stored byte is read every twelve weeks |
| `snapshot` | 00:00 UTC | the day's ZFS snapshot of the data's dataset; daily snapshots older than thirty days are destroyed |

Builds, parsed forms, pictures, and releases are never copied, because each can be made or fetched again. Runs of `backup` asked for while one is going are followed by exactly one more.

Each copy is a [restic](https://restic.net/) repository. A backup is tried on every copy before the job fails, so one copy that is down does not hold up the other. Where the data directory is on a ZFS dataset, a backup reads a snapshot taken for it, so every file in it is from one moment; elsewhere it reads the live directory.

## Why two machines

A copy that the collecting machine can delete is not safe from that machine: a mistake or a break-in there removes the captures and their backup together. So the collecting machine never holds a key to a copy's storage. It sends its backups to a small server elsewhere, the append host, which holds the storage keys and accepts new data only. Nothing in Riffle forgets a snapshot or prunes a repository.

The steps below use two copies, named `pcloud` and `b2` as the shipped job table names their secrets. The names are yours to choose; they are the names of the tables under `[jobs.backup.copies]` and of the secret files.

## Once, on the append host

These are commands for a machine that is not the collecting machine. Riffle is not installed on it.

1. Make the storage. For the B2 copy, create a bucket with Object Lock on and a default retention in compliance mode, and an application key for that bucket that may list, read, and write files and may not delete them. For the pCloud copy, make a folder for the repository.

2. Give [rclone](https://rclone.org/) a remote for each (`rclone config`), named here `b2` and `pcloud`.

3. Serve each repository through rclone's append-only front, with a user and password of its own that the collecting machine will hold. Run each as a service that restarts.

```sh
rclone serve restic --append-only --addr :8081 --htpasswd /etc/rclone/pcloud.htpasswd pcloud:riffle-restic
rclone serve restic --append-only --addr :8082 --htpasswd /etc/rclone/b2.htpasswd b2:your-bucket/riffle-restic
```

Put TLS in front of both ports, or serve them only over a private network between the two machines.

4. Create each repository once, from the append host, with a password you keep off both machines as well.

```sh
restic --repo rclone:pcloud:riffle-restic init
restic --repo rclone:b2:your-bucket/riffle-restic init
```

5. Keep the locked copy locked. restic writes and removes a small lock file on every run; through a key that cannot delete, a removal hides the file. Add a lifecycle rule on the bucket's `locks/` prefix that removes hidden files, and extend the retention of the repository's objects before it runs out, with a key that may extend retention and may not delete. Removing old snapshots from either repository is done from this host or by hand, never from the collecting machine.

## Once, on the collecting machine

1. Install restic.

2. Write the secrets, one line each. The repository files name the append host's front, with the user and password you gave it in step 3 above.

| File in `/etc/riffle/credentials` | Holds |
|---|---|
| `restic-repository-pcloud` | `rest:https://<user>:<password>@<append host>:8081/` |
| `restic-password-pcloud` | the pCloud repository's password |
| `restic-repository-b2` | `rest:https://<user>:<password>@<append host>:8082/` |
| `restic-password-b2` | the B2 repository's password |

3. Name the copies in the settings (`/etc/riffle/config.toml` for the system's units).

```toml
[jobs.backup]
dataset = "tank/riffle"
also = ["/srv/riffle/curation"]

[jobs.backup.copies.pcloud]
repository_file = "$CREDENTIALS_DIRECTORY/restic-repository-pcloud"
password_file = "$CREDENTIALS_DIRECTORY/restic-password-pcloud"

[jobs.backup.copies.b2]
repository_file = "$CREDENTIALS_DIRECTORY/restic-repository-b2"
password_file = "$CREDENTIALS_DIRECTORY/restic-password-b2"
```

`dataset` is the ZFS dataset the data directory is on. Leave it out on a machine without ZFS. `also` lists folders outside the data directory for the nightly backup.

4. Let the backup's account take and destroy snapshots of the dataset, and nothing else.

```sh
sudo zfs allow riffle-backup snapshot,destroy,mount tank/riffle
```

5. Install the timers ([Install the timers](install-the-timers.md)) and take the first backup by hand to see it work.

```sh
riffle jobs backup
riffle jobs status
```

`riffle jobs status` shows each copy's last backup, how many captures it does not hold yet with the oldest of them, when it was last read back, and when it was last restored in a drill. A copy that lacks a capture for longer than the backups' own period is a problem, and the status exits 3.

## Restore

A restore names the snapshot it restores. `latest` is refused, because the newest snapshot is the one most likely to hold whatever went wrong.

1. List what a copy holds, oldest first, and choose a snapshot from before the trouble.

```sh
riffle jobs snapshots b2
```

2. Restore it into an empty folder.

```sh
riffle jobs restore b2 <snapshot id> /srv/riffle-restored
```

restic verifies every file it writes. Riffle then proves the restored store the way the store proves itself: every record is read and checked against its index line and its SHA-256, and the index is checked against the digests. The command prints how many captures and digests it checked and exits 3 if anything does not match.

3. The folder is a data directory. Point `RIFFLE_DATA` at it, or move it into place, and install the timers.

## Drill

A drill is a restore you do while nothing is wrong, timed and written down.

```sh
riffle jobs drill b2 --before 2026-12-01
```

It restores the copy's newest snapshot from before that day into `drill` under the data directory, proves it as a restore does, removes it, and appends a line to `jobs/drills.jsonl` with the copy, the snapshot, how long it took, and what it found. Without `--before` it uses the newest snapshot. `riffle jobs status` shows each copy's last drill.

## Try it without a remote

A restic repository can be a local folder, which is how the tests run and a way to see the whole path before the append host exists.

```sh
restic --repo /tmp/riffle-copy init
```

Write `/tmp/riffle-copy` into a repository file and the password into a password file, name them under `[jobs.backup.copies.local]`, and run `riffle jobs backup`, `riffle jobs snapshots local`, and `riffle jobs drill local`.
