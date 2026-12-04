"""The orchestrator's part of the platform: the work that may run late, on reef.

    tasks.run(name, ...)          run one task and write its line in the job log
    tasks.TASKS                   every task, its function, and its hand-run command
    definitions.defs              the orchestrator's assets, jobs, schedules, and sensor

The collectors, backups, and heartbeat run on timers through ``riffle.jobs`` and never wait
on this package. This is the only package that imports the orchestrator, and only
``definitions`` does: the tasks run without it.
"""
