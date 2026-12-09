# This fork's switches

The `LARP_*` switches this fork adds to larp, and only those: larp's own are in
`docs/environment-variables.md`. Each is off unless set, and stays only if it proves itself
(`CLAUDE.md`). Where each is read, a comment says what it does.

| Switch | What it does | Read in | Changes a translation | State |
|---|---|---|---|---|
| `LARP_XASYNC_TIMER=1` | A delayed task-queue submission (`XTaskQueueSubmitDelayedCallback`, `XAsyncSchedule` with a delay) waits on one timer thread shared by all queues, instead of an OS thread started for each delay. The timer thread only queues a due task; where the title's code would run (an immediate port, a monitor, a canceled callback), the delivery gets a thread of its own, as before. From MiniXS (github.com/Androtim/MiniXS, `8e223f79`, GPL-3.0) | `crates/larp-hle/src/modules/xasync.rs`, `XASYNC_TIMER` | no | in, unmeasured: how often the title submits delayed callbacks is not known |
| `LARP_XASYNC_SPAWN_COUNT=1` | The task queues' thread pool counts the workers it started that have not yet come for a task as ready for one, so a burst of submissions starts one worker per task waiting, not one per submission while the first ones are still starting (each kept for good). A running worker is never counted, so a callback that waits on another still gets a worker for it. From MiniXS (github.com/Androtim/MiniXS, `8e223f79`, GPL-3.0) | `crates/larp-hle/src/modules/xasync.rs`, `XASYNC_SPAWN_COUNT` | no | in, unmeasured: how many workers the title's bursts start is not known |
