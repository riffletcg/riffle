//! The relay over a real outbox: what survives a stopped copy, what is tried again, and what
//! is set aside.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use riffle_service_kernel::db::{self, Database};
use riffle_service_kernel::{Problem, UserId};
use riffle_service_outbox::{Consumer, Event, Relay, Schedule, publish};
use riffle_service_testing::{TestDatabase, database};
use serde_json::json;
use uuid::Uuid;

const AREA: &str = "relayed";

/// A scratch database with one area whose migration installed an outbox.
async fn outboxed(name: &str) -> Option<TestDatabase> {
    let scratch = database(&format!("outbox_{name}"), &[AREA]).await?;
    let mut admin = scratch.admin().await;
    let migration = db::migration_role(AREA);
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "SET ROLE {migration}; SET search_path = {AREA}; SELECT kernel.install_outbox(); RESET ROLE;"
    )))
    .execute(&mut admin)
    .await
    .expect("the area's migration installs its outbox");
    Some(scratch)
}

/// Write an event about a user in the area's own transaction, and commit it or not.
async fn write(scratch: &TestDatabase, user: UserId, number: i64, commit: bool) {
    let area = Database::connect(&scratch.settings, &db::runtime_role(AREA)).unwrap();
    let mut tx = area.acting(user, user.into()).await.unwrap();
    publish(
        &mut tx,
        "relayed.happened",
        Some(user),
        &json!({ "number": number }),
    )
    .await
    .unwrap();
    if commit {
        tx.commit().await.unwrap();
    } else {
        tx.rollback().await.unwrap();
    }
}

/// Records the number of every event it takes, and fails the numbers it is told to.
#[derive(Default)]
struct Recording {
    taken: Mutex<Vec<i64>>,
    failing: Mutex<Vec<i64>>,
    hanging: bool,
}

impl Recording {
    fn taken(&self) -> Vec<i64> {
        self.taken.lock().unwrap().clone()
    }
}

#[async_trait]
impl Consumer for Recording {
    fn name(&self) -> &'static str {
        "test.recording"
    }

    async fn consume(&self, event: &Event) -> Result<(), Problem> {
        let number = event.payload["number"].as_i64().unwrap();
        if self.hanging {
            std::future::pending::<()>().await;
        }
        if self.failing.lock().unwrap().contains(&number) {
            return Err(Problem::unavailable(
                "test.refused",
                "Refused for the test.",
            ));
        }
        self.taken.lock().unwrap().push(number);
        Ok(())
    }
}

fn relay(scratch: &TestDatabase, consumer: Arc<Recording>, schedule: Schedule) -> Relay {
    let database = Database::connect(&scratch.settings, db::RELAY).unwrap();
    Relay::new(database, vec![AREA], vec![consumer]).with_schedule(schedule)
}

async fn count(scratch: &TestDatabase, table: &str) -> i64 {
    let mut admin = scratch.admin().await;
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM {AREA}.{table}"
    )))
    .fetch_one(&mut admin)
    .await
    .unwrap()
}

/// How many times event 1 has failed, and how many seconds until it is tried again.
async fn waits(admin: &mut sqlx::PgConnection) -> (i32, f64) {
    sqlx::query_as(
        "SELECT attempts, extract(epoch FROM due_at - now())::float8 FROM relayed.outbox \
         WHERE payload->>'number' = '1'",
    )
    .fetch_one(admin)
    .await
    .unwrap()
}

/// Make every waiting event due now, as if its wait had passed.
async fn wait_out(scratch: &TestDatabase) {
    let mut admin = scratch.admin().await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {AREA}.outbox SET due_at = now()"
    )))
    .execute(&mut admin)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_committed_event_outlives_a_copy_stopped_after_the_commit_and_mid_delivery() {
    let Some(scratch) = outboxed("stopped").await else {
        return;
    };
    let user = UserId(Uuid::now_v7());
    write(&scratch, user, 1, true).await;
    write(&scratch, user, 2, false).await;

    // The copy that wrote the event stops before its relay runs; another copy then takes the
    // event and stops in the middle of handing it over.
    let stopped = Arc::new(Recording {
        hanging: true,
        ..Recording::default()
    });
    let schedule = Schedule {
        lease: Duration::from_secs(1),
        ..Schedule::default()
    };
    let taken = relay(&scratch, stopped, schedule);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), taken.deliver())
            .await
            .is_err()
    );
    assert_eq!(count(&scratch, "outbox").await, 1, "no outbox row is lost");

    let next = Arc::new(Recording::default());
    let relay = relay(&scratch, next.clone(), schedule);
    assert_eq!(
        relay.deliver().await.unwrap(),
        0,
        "an event another copy holds waits"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(relay.deliver().await.unwrap(), 1);
    assert_eq!(
        next.taken(),
        [1],
        "the event rolled back with its change is never sent"
    );
    assert_eq!(count(&scratch, "outbox").await, 0);
}

#[tokio::test]
async fn a_failing_event_waits_longer_each_time_holds_back_only_its_own_users_events_and_is_set_aside()
 {
    let Some(scratch) = outboxed("failing").await else {
        return;
    };
    let (unlucky, other) = (UserId(Uuid::now_v7()), UserId(Uuid::now_v7()));
    write(&scratch, unlucky, 1, true).await;
    write(&scratch, unlucky, 2, true).await;
    write(&scratch, other, 3, true).await;
    let consumer = Arc::new(Recording::default());
    consumer.failing.lock().unwrap().push(1);
    let schedule = Schedule {
        attempts: 3,
        first_wait: Duration::from_secs(60),
        ..Schedule::default()
    };
    let relay = relay(&scratch, consumer.clone(), schedule);

    assert_eq!(relay.deliver().await.unwrap(), 1);
    assert_eq!(
        consumer.taken(),
        [3],
        "another user's event goes on while the first waits"
    );
    let mut admin = scratch.admin().await;
    let (attempts, wait) = waits(&mut admin).await;
    assert_eq!(attempts, 1);
    assert!(
        (50.0..=60.0).contains(&wait),
        "the first wait is a minute: {wait}"
    );
    assert_eq!(
        relay.deliver().await.unwrap(),
        0,
        "nothing is tried before it is due, and the user's later event waits behind it"
    );

    wait_out(&scratch).await;
    relay.deliver().await.unwrap();
    let (attempts, wait) = waits(&mut admin).await;
    assert_eq!(attempts, 2);
    assert!((110.0..=120.0).contains(&wait), "the wait doubles: {wait}");

    wait_out(&scratch).await;
    assert_eq!(relay.deliver().await.unwrap(), 0);
    let (event_attempts, failure): (i32, String) =
        sqlx::query_as("SELECT attempts, failure FROM relayed.outbox_dead")
            .fetch_one(&mut admin)
            .await
            .unwrap();
    assert_eq!((event_attempts, failure.as_str()), (3, "test.refused"));
    assert_eq!(relay.deliver().await.unwrap(), 1);
    assert_eq!(
        consumer.taken(),
        [3, 2],
        "the user's later event goes once the failing one is set aside"
    );
    assert_eq!(count(&scratch, "outbox").await, 0);
}

#[tokio::test]
async fn two_copies_delivering_at_once_hand_each_event_over_once_and_each_users_in_order() {
    let Some(scratch) = outboxed("together").await else {
        return;
    };
    let users: Vec<UserId> = (0..4).map(|_v| UserId(Uuid::now_v7())).collect();
    for (number, user) in (0..20).zip(users.iter().cycle()) {
        write(&scratch, *user, number, true).await;
    }
    let consumer = Arc::new(Recording::default());
    let (first, second) = (
        relay(&scratch, consumer.clone(), Schedule::default()),
        relay(&scratch, consumer.clone(), Schedule::default()),
    );
    let drain = |relay: Relay| async move { while relay.deliver().await.unwrap() > 0 {} };
    tokio::join!(drain(first), drain(second));

    let mut taken = consumer.taken();
    for user in 0..4 {
        let own: Vec<i64> = taken.iter().copied().filter(|n| n % 4 == user).collect();
        assert!(own.is_sorted(), "a user's events arrive in order: {own:?}");
    }
    taken.sort_unstable();
    assert_eq!(taken, (0..20).collect::<Vec<_>>());
}
