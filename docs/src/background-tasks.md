# Background Tasks

The persistence of background tasks is handled in a non-public schema in postgres. With saps, we can shoot off random background tasks to the execution queue and you can also schedule background tasks for individual times or periods.

> [!WARNING]
> The `#[background_task]` macro registers each task into a global registry **before `main` runs** so the worker pool can look tasks up by name. That registration relies on the [`ctor`](https://crates.io/crates/ctor) crate's pre-main initialization. If you're going to use background tasks, add `ctor` as a direct dependency in your crate's `Cargo.toml` — the macro expansion references it by name, and without the crate present the build will fail with an unresolved-path error.
>
> ```toml
> [dependencies]
> ctor = "1.0.6"
> ```

First, we need the following imports:

```rust
use saps_background_task::background_task;
use saps::background_tasks::dal::model::QueuedTask;
use saps::background_tasks::worker_pool::WorkerPool;
use saps::scheduled_tasks::dal::model::{ScheduledTask, register_scheduled_task};
use saps::scheduled_tasks::scheduler::Scheduler;
use saps::dal::connections::{LivePostGresPool, YieldPostGresPool};
use saps::sqlx::Executor;
```

We can then define the background tasks with the `background_task` macro with the following code:

```rust
#[background_task]
async fn add(one: i32, two: i32) {
    println!("add result: {}", one + two);
}

#[background_task]
fn ping_30s() {
    let _ = pool;
    println!("  [ping_30s]   tick @ {}", chrono::Utc::now().format("%H:%M:%S UTC"));
}

#[background_task]
fn ping_1m() {
    let _ = pool;
    println!("  [ping_1m]    tick @ {}", chrono::Utc::now().format("%H:%M:%S UTC"));
}

#[background_task]
fn ping_2m() {
    let _ = pool;
    println!("  [ping_2m]    tick @ {}", chrono::Utc::now().format("%H:%M:%S UTC"));
}

#[background_task]
fn daily_1915() {
    let _ = pool;
    println!("  [daily_1915] tick @ {}", chrono::Utc::now().format("%H:%M:%S UTC"));
}
```

We can then initialize the db schema with the code below:

```rust
let pool = LivePostGresPool::yield_pool();

// Wipe and recreate the queue table for a clean slate.
pool.execute("DROP TABLE IF EXISTS saps.queued_tasks CASCADE")
    .await
    .expect("failed to drop queued_tasks table");
pool.execute(QueuedTask::generate_migration_sql())
    .await
    .expect("failed to migrate queued_tasks");

// ScheduledTask::generate_migration_sql() drops the table internally.
pool.execute(ScheduledTask::generate_migration_sql())
    .await
    .expect("failed to migrate scheduled_tasks");
```

We now have the DB state setup for background tasks. We can now register some of these background tasks to run at certain intervals or times with the following code:

```rust
register_scheduled_task::<LivePostGresPool>(
    "ping_30s",
    serde_json::json!({}),
    "*/30 * * * * *", // every 30 seconds
).await.expect("register ping_30s");

register_scheduled_task::<LivePostGresPool>(
    "ping_1m",
    serde_json::json!({}),
    "0 * * * * *", // every minute on the :00
).await.expect("register ping_1m");

register_scheduled_task::<LivePostGresPool>(
    "ping_2m",
    serde_json::json!({}),
    "0 */2 * * * *", // every 2 minutes on the :00
).await.expect("register ping_2m");

register_scheduled_task::<LivePostGresPool>(
    "daily_1915",
    serde_json::json!({}),
    "0 15 19 * * *", // every day at 19:15:00 UTC
).await.expect("register daily_1915");
```

Our background tasks are now scheduled. We can kick off our worker pool and scheduler with the code below:

```rust
let mut worker_pool = WorkerPool::<LivePostGresPool>::new()
    .with_workers(2);
worker_pool.init_workers();

// Start the scheduler that posts due scheduled rows onto the queue.
// 10s interval (instead of the 5-minute default) so the every-30s and
// every-1-minute schedules become observable within the demo window.
println!("=== Starting Scheduler (10s poll) ===");
let mut scheduler = Scheduler::<LivePostGresPool>::new()
    .with_interval(10);
scheduler.init();
```

We can also shoot off an ad-hoc task to be processed on the worker queue with the following code:

```rust
let outcome = add::<LivePostGresPool>(1, 2).await;
```

Note that the `::<LivePostGresPool>` was added to the `add` function. This is because we need a handle to access the db pool. Remember, because it has the DB pool handle these background tasks can be involved in `#[db_test]` tests.
