# Install the timers

Riffle's work that runs by the clock is a table of jobs, `src/riffle/jobs/jobs.toml`. Each row is one job: a command, how long it may take, and when it runs. `riffle jobs install` writes one unit of the machine's scheduler for each row, and every unit runs its row the same way, through `riffle jobs run <name>`. This page installs the units on a Linux machine with systemd, says what a Mac does differently, and shows how to see that the units still match the table.

## What a run does

`riffle jobs run <name>` takes the job's lock, runs the command, appends one line to the job log under `jobs/log/` in the data directory, releases the lock, and exits with the command's exit code. If a run of the same job is still going, the new one writes a `locked` line and exits 0. A run that passes the job's time limit is stopped and exits 124. A run that is killed leaves a mark, and the next run of that job writes a `killed` line for it, so the log never has a hole.

List the jobs, with when each runs and its limit:

```sh
riffle jobs list
```

## On Linux, as the system

Installing as root gives each kind of job its own system account and hands a job only the secrets its row names. Installing as an ordinary user works too and is described below.

1. Make the accounts and the group they share. The data directory belongs to the group, and new files in it keep the group.

```sh
sudo groupadd --system riffle
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-collect
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-heartbeat
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-backup
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-reconcile
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-digest
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-status
sudo useradd --system --gid riffle --no-create-home --shell /usr/sbin/nologin riffle-shadow
sudo chgrp -R riffle "$RIFFLE_DATA"
sudo chmod -R g+rwX "$RIFFLE_DATA"
sudo find "$RIFFLE_DATA" -type d -exec chmod g+s {} +
```

2. Write the settings. A system unit reads `/etc/riffle/config.toml`. Every secret is named as a file under `$CREDENTIALS_DIRECTORY`, which systemd fills for each unit with only that unit's secrets, so one file serves every job.

```toml
[jobs]
monitor_file = "$CREDENTIALS_DIRECTORY/monitor"
notify_url_file = "$CREDENTIALS_DIRECTORY/notify"
rclone_config = "$CREDENTIALS_DIRECTORY/rclone.conf"
```

`notify_url_file` names the file that holds the address a failure notice is posted to, or `notify_url` gives the address in the settings file itself. The two were once named `notify_file` and `notify`. The old names are still read, and a `riffle jobs` command that reads the settings names on standard error each one to rename, so that `notify` names only the `riffle jobs notify` command.

The backup's settings are in [Back up and restore](back-up-and-restore.md), and the second capture's are in [Set up the second capture](set-up-the-second-capture.md).

3. Make the secrets' folder and a file for each secret a row names. systemd refuses to start a unit whose secret file is missing, so a secret you do not have yet is an empty file: an empty check address pings nothing, and an empty notice address sends nothing.

```sh
sudo install -d -m 0700 /etc/riffle/credentials
riffle jobs list --json | jq -r '.[].credentials[] | sub(".*="; "")' | sort -u | while read -r name; do sudo test -e "/etc/riffle/credentials/$name" || sudo install -m 0600 /dev/null "/etc/riffle/credentials/$name"; done
sudo test -e /etc/riffle/credentials/notify || sudo install -m 0600 /dev/null /etc/riffle/credentials/notify
```

What goes in each file:

| File | What it holds |
|---|---|
| `monitor-<job>` | The address of that job's check on the hosted monitor, one line. The run path asks `<address>/start` when the job starts, `<address>` when it ends well, and `<address>/fail` with the job's last line when it fails. |
| `notify` | The address a failure notice is posted to, one line. |
| `rclone-heartbeat.conf`, `rclone-reconcile.conf` | rclone's configuration for the heartbeat and for reading the second capture's bucket. See [Set up the second capture](set-up-the-second-capture.md). |
| `restic-repository-<copy>`, `restic-password-<copy>` | Where a backup copy is, and its password. See [Back up and restore](back-up-and-restore.md). |

4. Install the units and start their timers.

```sh
sudo RIFFLE_DATA="$RIFFLE_DATA" riffle jobs install
```

This writes `riffle-job-<name>.service` for every job, a `.timer` for a job that runs by the clock, a `.path` for a job that follows others, and one `riffle-job-notify@.service` into `/etc/systemd/system`, reloads systemd, and enables the timers and paths. A unit for a job that is no longer in the table is stopped and removed. Each service has `TimeoutStartSec` thirty seconds past the job's own limit, so the run path's limit acts first and writes the log line.

## See what differs

```sh
sudo RIFFLE_DATA="$RIFFLE_DATA" riffle jobs install --check
```

`--check` changes nothing. It prints each unit that is missing, differs from what the table asks for, or is extra, and exits 3 when there is one. Run it after an upgrade, and install again when it finds something.

## See how the machine stands

```sh
riffle jobs status
```

The status reads only files: the job log, the attempt logs, the collectors' saved state, the backups' and drills' records, and the build's manifest. It asks no scheduler. It names every job that is late (no run within its period and its limit), failed, or was killed mid-run, every feed that is late by its own learned cadence or failing, every wait a source asked for, each backup copy's last backup and what it lacks, and the last reading of the second capture. It exits 3 when there is a problem, so the `status-digest` job's check on the hosted monitor fails when it does.

## When a job fails

systemd starts `riffle-job-notify@<name>.service`, which runs `riffle jobs notify <name>` and posts one notice to the address `notify_url` or `notify_url_file` gives: the job, its last line, and the name of the runbook to open. A job that keeps failing is told once, and told again only after it has run well in between. The hosted monitor is the second way to hear: a job that stops running stops pinging, and the monitor raises that itself.

## As one user, without accounts

Run `riffle jobs install` without `sudo`. The units go to `~/.config/systemd/user`, every job runs as you, no secrets are handed over, and the settings are read from `~/.config/riffle/config.toml`, where `monitor_file` and the others name ordinary files. Timers of a user stop at logout unless lingering is on:

```sh
loginctl enable-linger "$USER"
```

## On a Mac

`riffle jobs install` writes one `gg.riffletcg.job.<name>.plist` for each job into `~/Library/LaunchAgents` and loads it. launchd differs in four ways:

- It has no accounts and hands over no secrets. Every job runs as you.
- It has no unit that runs when another fails, so each job runs with `--notify` and tells of its own failure.
- It keeps local time. The table's times are UTC, and the installer writes the local time they fall on today, so after the clocks change `riffle jobs install --check` shows the drift and installing again corrects it.
- It does not start a failed job again. A job's `retries` are honoured by systemd only.

A job's output goes to `jobs/output/<name>.log` in the data directory.

## Change the table

Edit `jobs.toml`, or keep your own copy and name it with `--table` on every `riffle jobs` command. A row's keys:

| Key | Meaning |
|---|---|
| `name` | The job's name: lower-case letters, digits, and hyphens. |
| `command` | The command and its words, as a list. |
| `timeout_seconds` | How long a run may take before it is stopped. |
| `every_seconds` | Start the job this often. |
| `at` | Start the job at these times, UTC: `"03:40"`, or `"Sun 05:30"` for one day of the week. |
| `after` | Start the job after any job whose name matches one of these patterns ends well. Requests made while it runs are followed by exactly one more run. |
| `retries`, `retry_seconds` | How many times a failed run is started again, and how long to wait before each. |
| `account` | The system account the job runs as, where the scheduler has accounts. |
| `credentials` | The secrets the job is handed. `"name"` hands it the file `name`; `"name=file"` hands it `file` under the name `name`. |
| `runbook` | The name of the runbook a failure notice points to. |
