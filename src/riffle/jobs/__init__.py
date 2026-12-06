"""The timer jobs: what runs, when, and how a person finds out that it did not.

Everything that runs on a timer is a row of one table, and every row is run the same way.

    table.read(path)                         read the table of jobs
    run(name)                                run one job: lock, run, one line in the log, its exit code
    record(run)                              append a run to the job log, for any scheduler's job
    install(table, target, check)            write the scheduler's units; say what differs
    status(table, settings)                  say what is late, what failed, and what is paused
    heartbeat.beat(...)                      write the heartbeat a second capture reads
    monitor.notify(job, table, monitor)      tell a person that a job failed, once
    backup.backup(settings)                  copy the store off the machine
    backup.restore(settings, copy, snapshot, target)
                                             restore a named snapshot and prove the store in it
    backup.drill(settings, copy)             restore into scratch, prove it, and write it down
    second.reconcile(definitions, settings)  read the second capture's bucket into the store

Nothing here knows what a job's command does, and nothing here reads the curation files or
the configuration: the command line reads them and hands over what a job needs.
"""

from riffle.jobs.log import Run, record
from riffle.jobs.running import run
from riffle.jobs.settings import Settings
from riffle.jobs.standing import Status, status
from riffle.jobs.table import Job, Table
from riffle.jobs.units import Change, Target, install

__all__ = [
    "Change",
    "Job",
    "Run",
    "Settings",
    "Status",
    "Table",
    "Target",
    "install",
    "record",
    "run",
    "status",
]
