//! What keeps one account's rows from another and one area's tables from another: row-level
//! security under every area's role, the schemas each role may use, the crates each area may
//! call, and erasure's one transaction across every area.

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use object_store::ObjectStore;
use object_store::memory::InMemory;
use riffle_service::areas;
use riffle_service_accounts::{self as accounts, Accounts};
use riffle_service_kernel::areas::AREAS;
use riffle_service_kernel::db;
use riffle_service_kernel::{Result, UserData, UserId};
use riffle_service_mail::Recorder;
use riffle_service_testing::service_root;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgConnection};

use crate::harness::{Harness, ORIGIN, Person, delete, get, post, put};
use crate::lists::save_list;
use crate::social::{group_of, public_person, write_profile};
use crate::sync::{change, let_read, push};

/// Leave rows of a person's own in as many areas as a person can reach.
async fn leave_rows(harness: &Harness, person: &Person) {
    let calls = [
        post(
            "/v1/accounts/consents",
            json!({ "purpose": "miss_report", "text_version": "2026-12" }),
        ),
        post(
            "/v1/accounts/tokens",
            json!({ "name": "Deck tool", "scopes": ["social:read"] }),
        ),
        post(
            "/v1/notifications/subscriptions",
            json!({ "kind": "social.followed", "channel": "email" }),
        ),
    ];
    for call in calls {
        let reply = harness.send(person.signed(call)).await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }
    write_profile(harness, person, false, "Only mine.")
        .await
        .expect(StatusCode::OK);
    let followed = public_person(harness).await;
    let blocked = harness.person().await;
    for path in [
        format!("/v1/social/follows/{}", followed.user),
        format!("/v1/moderation/blocks/{}", blocked.user),
    ] {
        harness
            .send(person.signed(put(&path, json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    leave_synced_rows(harness, person).await;
    let table = harness
        .send(person.signed(post(
            "/v1/play/tables",
            json!({ "game_id": "mtg", "kind": "match", "seats": 2 }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let result = format!(
        "/v1/play/tables/{}/result",
        table.body["table_id"].as_str().unwrap()
    );
    harness
        .send(person.signed(put(
            &result,
            json!({ "result": "draw", "games_won": 1, "games_lost": 1 }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    leave_shared_rows(harness, person).await;
}

/// Leave the rows a person makes with someone they share a group with: a collaborator on
/// their list, a suggestion on the other's, a trade, an event they organise and play in with
/// a judge call, and an overlay.
async fn leave_shared_rows(harness: &Harness, person: &Person) {
    let partner = harness.person().await;
    let group = group_of(harness, person, &[&partner]).await;
    save_list(harness, &partner, json!({ "visibility": "public" })).await;
    let space = riffle_service_kernel::SpaceId::from(partner.user);
    let made = harness
        .send(person.signed(post(
            "/v1/events",
            json!({ "group_id": group, "game_id": "mtg", "format": "modern", "kind": "pod",
                    "name": "Pod", "starts_at": "2026-12-04T19:00:00Z" }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let event = format!("/v1/events/{}", made.body["event_id"].as_str().unwrap());
    let calls = [
        put(
            &format!("/v1/lists/own/burn/collaborators/{}", partner.user.0),
            json!(null),
        ),
        post(
            &format!("/v1/lists/spaces/{space}/lists/burn/suggestions"),
            json!({ "note": "Try it." }),
        ),
        post(
            "/v1/trading/trades",
            json!({ "counterparty_id": partner.user, "note": "", "lines": [{ "side": "proposer", "product_id": "p-1", "qty": 1 }] }),
        ),
        put(&format!("{event}/registration"), json!(null)),
        put(
            &format!("{event}/registration/list"),
            json!({ "space_id": space, "list_id": "burn" }),
        ),
        post(
            "/v1/overlays/own",
            json!({ "channel": "Stream", "kind": "list", "sources": { "list_id": "burn" } }),
        ),
    ];
    for call in calls {
        let reply = harness.send(person.signed(call)).await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }
    harness
        .send(partner.signed(put(&format!("{event}/registration"), json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    for step in ["start", "rounds"] {
        let reply = harness
            .send(person.signed(post(&format!("{event}/{step}"), json!(null))))
            .await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }
    harness
        .send(person.signed(post(
            &format!("{event}/judge-calls"),
            json!({ "round": 1, "table_no": 1 }),
        )))
        .await
        .expect(StatusCode::CREATED);
}

/// Leave rows of every kind that syncs, sealed, and readable ones with what the service
/// keeps beside them: a list's lines and link, and a transaction's lines.
async fn leave_synced_rows(harness: &Harness, person: &Person) {
    let sealed = [
        "folders",
        "lists",
        "list_versions",
        "holdings",
        "locations",
        "binders",
        "binder_holdings",
        "ledger_accounts",
        "ledger_transactions",
        "imports",
        "import_rows",
        "price_alerts",
        "custom_items",
        "rank_readings",
        "game_logs",
    ]
    .map(|entity| change(person, entity, &format!("sealed-{entity}"), "create", None));
    for entity in ["lists", "list_versions", "ledger_transactions"] {
        let_read(harness, person, entity).await;
    }
    let list = json!({ "name": "Burn", "game": "mtg", "kind": "deck", "visibility": "link" });
    let version = json!({ "list_id": "burn", "game": "mtg", "text": "4 Lightning Bolt\n" });
    let bought = json!({ "kind": "acquire", "date": "2026-12-02", "entries": [{ "holding_id": "sealed-holdings", "qty": 1 }] });
    let readable = [
        change(person, "lists", "burn", "create", Some(list)),
        change(
            person,
            "list_versions",
            "burn-1",
            "new_version",
            Some(version),
        ),
        change(
            person,
            "ledger_transactions",
            "bought",
            "acquire",
            Some(bought),
        ),
        change(person, "folders", "sealed-folders", "delete", None),
    ];
    let mut readable = readable;
    readable[3]["base_version"] = json!(1);
    let answers = push(
        harness,
        person,
        &[sealed.as_slice(), readable.as_slice()].concat(),
    )
    .await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    harness
        .send(person.signed(post("/v1/lists/own/burn/links", json!(null))))
        .await
        .expect(StatusCode::CREATED);
}

/// Every table of the service's areas whose rows belong to one account or one space, with
/// the column that names it, as its row-level security policy says.
async fn owned_tables(admin: &mut PgConnection) -> Vec<(String, String, String)> {
    let schemas: Vec<String> = areas().iter().map(|(area, _)| (*area).to_owned()).collect();
    sqlx::query_as(
        "SELECT schemaname::text, tablename::text, substring(qual FROM '^\\((\\w+) = kernel\\.acting_') \
         FROM pg_policies WHERE policyname = 'owned' AND schemaname = ANY($1) ORDER BY 1, 2",
    )
    .bind(&schemas)
    .fetch_all(admin)
    .await
    .expect("the policies are readable")
}

#[tokio::test]
async fn one_account_never_reads_or_changes_another_accounts_rows_even_by_naming_its_id() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, intruder) = (harness.person().await, harness.person().await);
    leave_rows(&harness, &owner).await;

    let mut admin = harness.database.admin().await;
    let mut checked = Vec::new();
    for (schema, table, owner_column) in owned_tables(&mut admin).await {
        let owned: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM {schema}.{table} WHERE {owner_column} = $1"
        )))
        .bind(owner.user.0)
        .fetch_one(&mut admin)
        .await
        .unwrap();
        let role = db::runtime_role(&schema);
        let readable: bool = sqlx::query_scalar("SELECT has_table_privilege($1, $2, 'SELECT')")
            .bind(&role)
            .bind(format!("{schema}.{table}"))
            .fetch_one(&mut admin)
            .await
            .unwrap();
        if owned > 0 && readable {
            let database = harness.role(&role);
            let mut tx = database
                .acting(intruder.user, intruder.user.into())
                .await
                .unwrap();
            let seen: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT count(*) FROM {table} WHERE {owner_column} = $1"
            )))
            .bind(owner.user.0)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            assert_eq!(
                seen, 0,
                "{role} acting for one account read another's rows in {schema}.{table}"
            );
            let changed = sqlx::query(AssertSqlSafe(format!(
                "UPDATE {table} SET {owner_column} = {owner_column} WHERE {owner_column} = $1"
            )))
            .bind(owner.user.0)
            .execute(&mut *tx)
            .await
            .map_or(0, |done| done.rows_affected());
            assert_eq!(
                changed, 0,
                "{role} acting for one account changed another's rows in {schema}.{table}"
            );
            checked.push(format!("{schema}.{table}"));
        }
    }
    for expected in [
        "accounts.sessions",
        "accounts.consents",
        "accounts.tokens",
        "accounts.spaces",
        "moderation.blocks",
        "social.profiles",
        "social.follows",
        "lists.lists",
        "lists.list_versions",
        "lists.list_entries",
        "lists.list_links",
        "lists.change_log",
        "lists.tombstones",
        "collection.holdings",
        "collection.ledger_transactions",
        "collection.ledger_entries",
        "collection.change_log",
        "collection.imports",
        "collection.import_rows",
        "market.price_alerts",
        "lists.custom_items",
        "lists.list_collaborators",
        "lists.suggestions",
        "lists.moderated",
        "play.play_tables",
        "play.results",
        "play.rank_readings",
        "play.game_logs",
        "trading.trades",
        "events.events",
        "events.registrations",
        "events.judge_calls",
        "overlays.overlays",
    ] {
        assert!(
            checked.iter().any(|table| table == expected),
            "{expected} was not checked: {checked:?}"
        );
    }
}

/// How many rows of one account each owned table of every area holds.
async fn owned_counts(admin: &mut PgConnection, user: UserId) -> Vec<(String, i64)> {
    let mut counts = Vec::new();
    for (schema, table, owner_column) in owned_tables(admin).await {
        let owned: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM {schema}.{table} WHERE {owner_column} = $1"
        )))
        .bind(user.0)
        .fetch_one(&mut *admin)
        .await
        .unwrap();
        counts.push((format!("{schema}.{table}"), owned));
    }
    counts
}

#[tokio::test]
async fn every_area_holding_a_persons_rows_exports_them_and_erasure_leaves_none_in_any_table() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    leave_rows(&harness, &person).await;
    let mut admin = harness.database.admin().await;
    let held: Vec<(String, i64)> = owned_counts(&mut admin, person.user)
        .await
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .collect();

    let export = harness
        .send(person.signed(post("/v1/accounts/export", json!(null))))
        .await
        .expect(StatusCode::OK);
    for (table, _) in &held {
        let area = table.split('.').next().unwrap_or_default();
        let exported = &export.body["areas"][area];
        assert!(
            exported.as_object().is_some_and(|parts| !parts.is_empty()),
            "{table} holds the person's rows and the {area} area exports nothing"
        );
    }

    harness
        .service
        .accounts
        .erase_account(person.user)
        .await
        .expect("the account is erased");
    let left: Vec<(String, i64)> = owned_counts(&mut admin, person.user)
        .await
        .into_iter()
        .filter(|(table, count)| *count > 0 && table != "accounts.users")
        .collect();
    assert!(left.is_empty(), "erasure left rows behind: {left:?}");
    let marked: bool = sqlx::query_scalar("SELECT changes.erased($1)")
        .bind(person.user.0)
        .fetch_one(&mut admin)
        .await
        .unwrap();
    assert!(
        marked,
        "a device that comes back is told the account was erased"
    );
}

#[tokio::test]
async fn a_row_cannot_be_written_in_another_accounts_name() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, intruder) = (harness.person().await, harness.person().await);
    let database = harness.role(&db::runtime_role(accounts::AREA));
    let mut tx = database
        .acting(intruder.user, intruder.user.into())
        .await
        .unwrap();
    let written = sqlx::query(
        "INSERT INTO consents (consent_id, user_id, purpose, text_version) VALUES (gen_random_uuid(), $1, 'miss_report', 'forged')",
    )
    .bind(owner.user.0)
    .execute(&mut *tx)
    .await;
    let error = written
        .expect_err("row-level security refuses the row")
        .to_string();
    assert!(error.contains("row-level security"), "{error}");
}

#[tokio::test]
async fn a_route_given_another_accounts_id_answers_as_if_nothing_were_there() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, intruder) = (harness.person().await, harness.person().await);
    let token = harness
        .send(owner.signed(post(
            "/v1/accounts/tokens",
            json!({ "name": "Deck tool", "scopes": ["social:read"] }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let sessions = harness
        .send(owner.signed(get("/v1/accounts/sessions")))
        .await
        .expect(StatusCode::OK);

    let token_path = format!(
        "/v1/accounts/tokens/{}",
        token.body["token_id"].as_str().unwrap()
    );
    let session_path = format!(
        "/v1/accounts/sessions/{}",
        sessions.body[0]["session_id"].as_str().unwrap()
    );
    for path in [&token_path, &session_path] {
        harness
            .send(intruder.signed(delete(path)))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }

    let tokens = harness
        .send(owner.signed(get("/v1/accounts/tokens")))
        .await
        .expect(StatusCode::OK);
    assert!(tokens.body[0]["revoked_at"].is_null());
    harness
        .send(owner.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn an_areas_role_cannot_reach_another_areas_schema() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let mut admin = harness.database.admin().await;
    let names: Vec<&str> = areas().iter().map(|(area, _)| *area).collect();
    for own in &names {
        for other in names.iter().filter(|other| *other != own) {
            let reaches: bool = sqlx::query_scalar("SELECT has_schema_privilege($1, $2, 'USAGE')")
                .bind(db::runtime_role(own))
                .bind(other)
                .fetch_one(&mut admin)
                .await
                .unwrap();
            assert!(!reaches, "the {own} area's role may use the {other} schema");
        }
    }
    let social = harness.role(&db::runtime_role("social"));
    let error = sqlx::query("SELECT count(*) FROM accounts.users")
        .fetch_one(social.pool())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("permission denied"), "{error}");
}

#[tokio::test]
async fn every_areas_tables_force_row_level_security_and_no_serving_role_can_pass_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let mut admin = harness.database.admin().await;
    let names: Vec<&str> = areas().iter().map(|(area, _)| *area).collect();
    // The record of which migrations ran is the migration role's alone and holds no one's rows.
    let unprotected: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I', n.nspname, c.relname) FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = ANY($1) AND c.relkind IN ('r', 'p') AND c.relname <> '_sqlx_migrations' \
           AND NOT (c.relrowsecurity AND c.relforcerowsecurity) \
         ORDER BY 1",
    )
    .bind(&names)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert!(
        unprotected.is_empty(),
        "these tables do not enable and force row-level security: {unprotected:?}"
    );

    // Every role but the dump's serves requests or runs a worker, and none may be a superuser,
    // pass row-level security, or own what it reads; only a migration role owns tables.
    let roles = db::roles(&names);
    let unsafe_roles: Vec<String> = sqlx::query_scalar(
        "SELECT r.rolname::text FROM pg_roles r WHERE r.rolname = ANY($1) AND r.rolname <> $2 \
           AND (r.rolsuper OR r.rolbypassrls OR r.rolcreaterole OR r.rolcreatedb \
                OR (r.rolname NOT LIKE '%\\_migrate' \
                    AND EXISTS (SELECT FROM pg_class c WHERE c.relowner = r.oid))) \
         ORDER BY 1",
    )
    .bind(&roles)
    .bind(db::DUMP)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert!(
        unsafe_roles.is_empty(),
        "these roles are a superuser, pass row-level security, or own tables: {unsafe_roles:?}"
    );
    // A migration role never acts while a request is served, so no policy names one: what a
    // policy asks, it asks through the area's definer role. A released table's `owner` policy
    // is not asked while serving: it lets the functions the release load calls open and drop
    // partitions as the table's owner.
    let migrators: Vec<String> = names.iter().map(|area| db::migration_role(area)).collect();
    let migrators_in_policies: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I %I', p.schemaname, p.tablename, p.policyname) FROM pg_policies p \
         WHERE p.roles && $1::text[]::name[] \
           AND NOT (p.policyname = 'owner' AND EXISTS (SELECT FROM pg_policies l \
                    WHERE (l.schemaname, l.tablename, l.policyname) = (p.schemaname, p.tablename, 'load'))) \
         ORDER BY 1",
    )
    .bind(&migrators)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert!(
        migrators_in_policies.is_empty(),
        "these policies name a migration role: {migrators_in_policies:?}"
    );
    let definers: Vec<String> = names.iter().map(|area| db::definer_role(area)).collect();
    let definers_log_in: Vec<String> = sqlx::query_scalar(
        "SELECT rolname::text FROM pg_roles WHERE rolname = ANY($1) AND rolcanlogin ORDER BY 1",
    )
    .bind(&definers)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert!(
        definers_log_in.is_empty(),
        "these definer roles can log in: {definers_log_in:?}"
    );
    let dump_reads_only: bool = sqlx::query_scalar(
        "SELECT rolbypassrls AND NOT rolsuper AND NOT EXISTS \
           (SELECT FROM pg_class WHERE relowner = pg_roles.oid) FROM pg_roles WHERE rolname = $1",
    )
    .bind(db::DUMP)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert!(
        dump_reads_only,
        "the dump's role reads past row-level security and owns nothing"
    );
}

#[test]
fn an_area_depends_only_on_the_areas_whose_interfaces_it_may_call() {
    let folder = service_root().join("crates/areas");
    let mut seen = 0;
    for area in AREAS {
        let manifest = folder.join(area.name).join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(&manifest) {
            seen += 1;
            let dependencies = text.split("[dependencies]").nth(1).unwrap_or_default();
            let dependencies = dependencies.split("\n[").next().unwrap_or_default();
            for line in dependencies.lines() {
                let name = line.split(['=', '.', ' ']).next().unwrap_or_default();
                if let Some(called) = name.strip_prefix("riffle-service-")
                    && AREAS.iter().any(|other| other.name == called)
                {
                    assert!(
                        area.depends_on.contains(&called),
                        "the {} area calls {called}, which it may not",
                        area.name
                    );
                }
            }
        }
    }
    assert_eq!(
        seen,
        areas().len(),
        "every area this program serves has a crate"
    );
}

/// An area whose part of an erasure always fails.
struct Failing;

#[async_trait]
impl UserData for Failing {
    fn area(&self) -> &'static str {
        "moderation"
    }

    async fn export(&self, _user: UserId) -> Result<Value> {
        Ok(Value::Null)
    }

    async fn erase(&self, erasure: &mut PgConnection, _user: UserId) -> Result<()> {
        sqlx::query("SELECT 1 / 0").execute(erasure).await?;
        Ok(())
    }
}

#[tokio::test]
async fn an_erasure_across_areas_rolls_back_whole_when_one_part_fails() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = public_person(&harness).await;
    let erasure_log = Arc::new(InMemory::new());
    let accounts = Accounts::new(
        &harness.database.settings,
        accounts::Settings::at(ORIGIN.parse().unwrap()),
        Arc::new(Recorder::default()),
        erasure_log.clone(),
        None,
        None,
    )
    .unwrap();
    let wired: Vec<Arc<dyn UserData>> = vec![
        Arc::new(accounts.clone()),
        Arc::new(harness.service.social.clone()),
        Arc::new(Failing),
    ];
    accounts.wire_user_data(&wired);

    accounts
        .erase_account(person.user)
        .await
        .expect_err("the failing part stops the erasure");

    let mut admin = harness.database.admin().await;
    let (address, sessions, profiles): (bool, i64, i64) = sqlx::query_as(
        "SELECT (SELECT email IS NOT NULL AND deleted_at IS NULL FROM accounts.users WHERE user_id = $1), \
                (SELECT count(*) FROM accounts.sessions WHERE user_id = $1), \
                (SELECT count(*) FROM social.profiles WHERE user_id = $1)",
    )
    .bind(person.user.0)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!(
        (address, sessions, profiles),
        (true, 1, 1),
        "the accounts and social parts were undone"
    );
    let logged = erasure_log.list_with_delimiter(None).await.unwrap();
    assert!(logged.objects.is_empty(), "nothing was logged as erased");
    harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
}
