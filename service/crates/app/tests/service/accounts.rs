//! The accounts area: signing in, sessions, tokens, outside apps' grants, consents, keys,
//! export, erasure, and what staff may do, each through its routes and each refusal through
//! its code.

use std::time::{Duration, SystemTime};

use axum::body::Body as AxumBody;
use axum::http::{Method, Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use http_body_util::BodyExt;
use object_store::ObjectStoreExt;
use object_store::path::Path;
use riffle_service::config::Mail;
use riffle_service_accounts::{LINK_COOKIE, SESSION_COOKIE, s256};
use riffle_service_changes::Synced;
use riffle_service_idempotency::HEADER;
use riffle_service_testing::release;
use serde_json::{Value, json};
use tower::ServiceExt;
use url::form_urlencoded;
use webauthn_authenticator_rs::prelude::{
    CreationChallengeResponse, PublicKeyCredential, RequestChallengeResponse, Url,
    WebauthnAuthenticator,
};
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

use crate::harness::{Harness, ORIGIN, Person, Reply, delete, get, post, post_bytes, put};
use crate::social::{handle_of, write_profile};

/// A `Cookie` header carrying a session and a link's binder at once.
fn both_cookies(session: &str, binder: &str) -> String {
    format!("{SESSION_COOKIE}={session}; {LINK_COOKIE}={binder}")
}

/// A browser's binder from a reply that asked for a link.
fn binder(reply: &Reply) -> String {
    reply
        .cookie(LINK_COOKIE)
        .expect("a browser is bound to its link")
}

/// Run a statement as the database's owner with one id bound, to set a scene no route can.
async fn as_owner(harness: &Harness, sql: &'static str, id: uuid::Uuid) {
    let mut admin = harness.database.admin().await;
    sqlx::query(sql)
        .bind(id)
        .execute(&mut admin)
        .await
        .expect("the owner can set the scene");
}

/// Make the person's sessions look as if they proved who they are an hour ago.
async fn go_stale(harness: &Harness, person: &Person) {
    as_owner(
        harness,
        "UPDATE accounts.sessions SET authenticated_at = now() - interval '1 hour' WHERE user_id = $1",
        person.user.0,
    )
    .await;
}

/// Sign the person in again in another browser, and return that browser's session.
async fn another_browser(harness: &Harness, person: &Person) -> String {
    let asked = harness
        .send(person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    let redeem = post(
        "/v1/accounts/email-links/redeem",
        json!({ "token": harness.emailed_token(&person.email) }),
    )
    .header(
        "cookie",
        &format!(
            "{LINK_COOKIE}={}",
            binder(&asked.expect(StatusCode::ACCEPTED))
        ),
    );
    let started = harness
        .send(person.anonymous(redeem))
        .await
        .expect(StatusCode::OK);
    started
        .cookie(SESSION_COOKIE)
        .expect("a browser gets a session")
}

/// The same person in another browser.
fn in_browser(person: &Person, session: String) -> Person {
    let mut other = Person::stranger();
    other.email = person.email.clone();
    other.user = person.user;
    other.session = session;
    other
}

fn mail_count(harness: &Harness, email: &str) -> usize {
    harness
        .mail
        .sent()
        .iter()
        .filter(|message| message.to == email)
        .count()
}

#[tokio::test]
async fn a_link_makes_an_account_and_signs_its_browser_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let me = harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["email"], person.email);
    assert_eq!(me.body["space_id"], me.body["user_id"]);
    assert_eq!(
        (me.body["has_keys"].clone(), me.body["passkeys"].clone()),
        (json!(false), json!(0))
    );
    assert_eq!(me.body["space"]["home_currency"], "USD");
    let link = harness
        .mail
        .last_to(&person.email)
        .expect("a link was sent");
    assert!(
        link.text.contains(&format!("{ORIGIN}/sign-in/link?token=")),
        "{}",
        link.text
    );
}

#[tokio::test]
async fn asking_for_a_link_never_says_whether_the_address_is_known() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let stranger = Person::stranger();
    let known = harness
        .send(stranger.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    let unknown = harness
        .send(stranger.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": stranger.email }),
        )))
        .await;
    assert_eq!((known.status, known.body), (unknown.status, unknown.body));
}

#[tokio::test]
async fn with_no_mail_provider_a_link_is_refused_and_none_is_sent() {
    let Some(harness) = Harness::with(|config| config.mail = Mail::Off).await else {
        return;
    };
    let stranger = Person::stranger();
    harness
        .send(stranger.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": stranger.email }),
        )))
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "mail.off");
}

#[tokio::test]
async fn a_link_signs_an_existing_account_in_and_ends_the_session_it_was_opened_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let asked = harness
        .send(person.signed(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    let redeem = post(
        "/v1/accounts/email-links/redeem",
        json!({ "token": harness.emailed_token(&person.email) }),
    )
    .header("cookie", &both_cookies(&person.session, &binder(&asked)));
    let started = harness
        .send(person.anonymous(redeem))
        .await
        .expect(StatusCode::OK);
    assert_eq!(started.body["user_id"], json!(person.user));
    let renewed = in_browser(
        &person,
        started
            .cookie(SESSION_COOKIE)
            .expect("a new session is set"),
    );
    harness
        .send(renewed.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_link_opens_only_in_the_browser_that_asked_for_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = Person::stranger();
    let asked = harness
        .send(person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    let token = harness.emailed_token(&person.email);
    let body = json!({ "token": token, "age": 30 });
    harness
        .send(person.anonymous(post("/v1/accounts/email-links/redeem", body.clone())))
        .await
        .refused(StatusCode::FORBIDDEN, "accounts.link_elsewhere");
    let wrong = post("/v1/accounts/email-links/redeem", body.clone())
        .header("cookie", &format!("{LINK_COOKIE}=rfb_wrong"));
    harness
        .send(person.anonymous(wrong))
        .await
        .refused(StatusCode::FORBIDDEN, "accounts.link_elsewhere");
    let right = post("/v1/accounts/email-links/redeem", body)
        .header("cookie", &format!("{LINK_COOKIE}={}", binder(&asked)));
    harness
        .send(person.anonymous(right))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn a_link_works_once_and_not_after_it_runs_out() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let asked = harness
        .send(person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    let redeem = || {
        post(
            "/v1/accounts/email-links/redeem",
            json!({ "token": harness.emailed_token(&person.email) }),
        )
        .header("cookie", &format!("{LINK_COOKIE}={}", binder(&asked)))
    };
    harness
        .send(person.anonymous(redeem()))
        .await
        .expect(StatusCode::OK);
    harness
        .send(person.anonymous(redeem()))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.link_invalid");

    let asked = harness
        .send(person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    as_owner(
        &harness,
        "UPDATE accounts.email_links SET expires_at = now() - interval '1 second' \
         WHERE email = (SELECT email FROM accounts.users WHERE user_id = $1)",
        person.user.0,
    )
    .await;
    let late = post(
        "/v1/accounts/email-links/redeem",
        json!({ "token": harness.emailed_token(&person.email) }),
    )
    .header("cookie", &format!("{LINK_COOKIE}={}", binder(&asked)));
    harness
        .send(person.anonymous(late))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.link_invalid");
}

#[tokio::test]
async fn a_new_account_needs_an_age_at_or_above_the_minimum() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = Person::stranger();
    let asked = harness
        .send(person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        )))
        .await;
    let cookie = format!("{LINK_COOKIE}={}", binder(&asked));
    let token = harness.emailed_token(&person.email);
    let redeem =
        |body: Value| post("/v1/accounts/email-links/redeem", body).header("cookie", &cookie);
    harness
        .send(person.anonymous(redeem(json!({ "token": token }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.age_required");
    let young = harness
        .send(person.anonymous(redeem(json!({ "token": token, "age": 12 }))))
        .await;
    let young = young.refused(StatusCode::FORBIDDEN, "accounts.too_young");
    assert_eq!(young.body["params"]["minimum_age"], 13);
    harness
        .send(person.anonymous(redeem(json!({ "token": token, "age": 13 }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.link_invalid");
}

#[tokio::test]
async fn an_address_that_is_not_one_is_refused() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = Person::stranger();
    for email in ["", "player", "a b@riffle.test"] {
        harness
            .send(person.anonymous(post("/v1/accounts/email-links", json!({ "email": email }))))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.email_invalid");
    }
    harness
        .send(person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "address": person.email }),
        )))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.body_malformed");
}

#[tokio::test]
async fn a_device_holds_its_binder_and_its_tokens_itself() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let device = Person::stranger();
    let asked = harness
        .send(device.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": device.email, "client": "device" }),
        )))
        .await
        .expect(StatusCode::ACCEPTED);
    assert!(asked.cookie(LINK_COOKIE).is_none());
    let binder = asked.body["binder"]
        .as_str()
        .expect("a device is given its binder")
        .to_owned();
    let body = json!({ "token": harness.emailed_token(&device.email), "binder": binder, "age": 30, "client": "device" });
    let started = harness
        .send(device.anonymous(post("/v1/accounts/email-links/redeem", body)))
        .await
        .expect(StatusCode::OK);
    assert!(started.cookie(SESSION_COOKIE).is_none());
    assert_eq!(started.body["access_expires_in"], 900);
    let access = started.body["access_token"]
        .as_str()
        .expect("a device gets an access token");
    assert!(
        started.body["refresh_token"]
            .as_str()
            .is_some_and(|token| token.starts_with("rfr"))
    );
    let me = harness
        .send(device.bearing(access, get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["email"], device.email);
}

#[tokio::test]
async fn a_refresh_token_is_traded_once_and_sending_it_again_ends_the_session() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let device = Person::stranger();
    let asked = harness
        .send(device.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": device.email, "client": "device" }),
        )))
        .await;
    let body = json!({
        "token": harness.emailed_token(&device.email), "binder": asked.body["binder"], "age": 30, "client": "device",
    });
    let first = harness
        .send(device.anonymous(post("/v1/accounts/email-links/redeem", body)))
        .await
        .expect(StatusCode::OK);
    let refresh = |token: &Value| {
        post(
            "/v1/accounts/sessions/refresh",
            json!({ "refresh_token": token }),
        )
    };
    let second = harness
        .send(device.anonymous(refresh(&first.body["refresh_token"])))
        .await
        .expect(StatusCode::OK);
    assert_eq!(second.body["session_id"], first.body["session_id"]);
    assert_ne!(second.body["refresh_token"], first.body["refresh_token"]);
    let old = first.body["access_token"].as_str().unwrap();
    harness
        .send(device.bearing(old, get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    let new = second.body["access_token"].as_str().unwrap();
    harness
        .send(device.bearing(new, get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);

    // Whoever sends the traded token again, the device or someone who copied it, nobody can
    // tell which, so the session ends for both.
    harness
        .send(device.anonymous(refresh(&first.body["refresh_token"])))
        .await
        .refused(StatusCode::UNAUTHORIZED, "accounts.refresh_refused");
    harness
        .send(device.bearing(new, get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    harness
        .send(device.anonymous(refresh(&second.body["refresh_token"])))
        .await
        .refused(StatusCode::UNAUTHORIZED, "accounts.refresh_refused");
}

#[tokio::test]
async fn two_refreshes_with_one_token_at_once_never_both_succeed() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let device = Person::stranger();
    let asked = harness
        .send(device.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": device.email, "client": "device" }),
        )))
        .await;
    let body = json!({
        "token": harness.emailed_token(&device.email), "binder": asked.body["binder"], "age": 30, "client": "device",
    });
    let started = harness
        .send(device.anonymous(post("/v1/accounts/email-links/redeem", body)))
        .await
        .expect(StatusCode::OK);
    let refresh = || {
        harness.send(device.anonymous(post(
            "/v1/accounts/sessions/refresh",
            json!({ "refresh_token": started.body["refresh_token"] }),
        )))
    };
    let (one, other) = tokio::join!(refresh(), refresh());
    let traded = [&one, &other]
        .iter()
        .filter(|reply| reply.status == StatusCode::OK)
        .count();
    assert!(traded <= 1, "{} and {}", one.body, other.body);
}

#[tokio::test]
async fn asking_for_links_too_often_is_refused_for_a_while() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = Person::stranger();
    let ask = || {
        person.anonymous(post(
            "/v1/accounts/email-links",
            json!({ "email": person.email }),
        ))
    };
    for _v in 0..5 {
        harness.send(ask()).await.expect(StatusCode::ACCEPTED);
    }
    let refused = harness
        .send(ask())
        .await
        .refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");
    let wait: u64 = refused.headers["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=900).contains(&wait), "{wait}");
    assert_eq!(mail_count(&harness, &person.email), 5);
}

#[tokio::test]
async fn one_address_may_try_to_sign_in_only_so_often() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let stranger = Person::stranger();
    for number in 0..20 {
        let email = format!("limit-{number}-{}", stranger.email);
        harness
            .send(stranger.anonymous(post("/v1/accounts/email-links", json!({ "email": email }))))
            .await
            .expect(StatusCode::ACCEPTED);
    }
    let refused = harness
        .send(stranger.anonymous(post(
            "/v1/accounts/passkeys/authentication/start",
            json!({}),
        )))
        .await
        .refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");
    assert!(refused.headers.contains_key("retry-after"));
    let elsewhere = Person::stranger();
    harness
        .send(elsewhere.anonymous(post(
            "/v1/accounts/passkeys/authentication/start",
            json!({}),
        )))
        .await
        .expect(StatusCode::OK);
}

/// A passkey made by a software authenticator, which does every step a browser's would.
struct Authenticator {
    soft: SoftPasskey,
    origin: Url,
}

impl Authenticator {
    fn new() -> Self {
        Self {
            soft: SoftPasskey::new(true),
            origin: Url::parse(ORIGIN).unwrap(),
        }
    }

    /// Add a passkey to the person's account, and return its id as the routes name it.
    async fn register(&mut self, harness: &Harness, person: &Person) -> String {
        let started = harness
            .send(person.signed(post("/v1/accounts/passkeys/registration/start", json!({}))))
            .await
            .expect(StatusCode::OK);
        assert_eq!(
            started.body["options"]["publicKey"]["extensions"]["prf"],
            json!({}),
            "the options ask for the authenticator's pseudo-random function"
        );
        let options: CreationChallengeResponse =
            serde_json::from_value(started.body["options"].clone()).unwrap();
        let credential = self
            .soft
            .do_registration(self.origin.clone(), options)
            .expect("the authenticator registers");
        let finish = json!({ "ceremony": started.body["ceremony"], "name": "Laptop", "credential": credential });
        let added = harness
            .send(person.signed(post("/v1/accounts/passkeys/registration/finish", finish)))
            .await
            .expect(StatusCode::CREATED);
        assert_eq!(added.body["name"], "Laptop");
        added.body["credential_id"].as_str().unwrap().to_owned()
    }

    /// Answer a sign-in ceremony as a browser would. The software authenticator keeps no
    /// resident keys, so it is told which credential to use and the user's id is added, as a
    /// platform authenticator returns it.
    async fn assert(
        &mut self,
        harness: &Harness,
        person: &Person,
        credential_id: &str,
    ) -> (Value, PublicKeyCredential) {
        let started = harness
            .send(person.anonymous(post(
                "/v1/accounts/passkeys/authentication/start",
                json!({}),
            )))
            .await
            .expect(StatusCode::OK);
        let mut options = started.body["options"].clone();
        options["publicKey"]["allowCredentials"] =
            json!([{ "type": "public-key", "id": credential_id }]);
        let options: RequestChallengeResponse = serde_json::from_value(options).unwrap();
        let mut credential = self
            .soft
            .do_authentication(self.origin.clone(), options)
            .expect("the authenticator signs");
        credential.response.user_handle = Some(person.user.0.as_bytes().to_vec());
        (started.body["ceremony"].clone(), credential)
    }
}

#[tokio::test]
async fn a_passkey_is_added_and_then_signs_its_owner_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let mut authenticator = Authenticator::new();
    let credential_id = authenticator.register(&harness, &person).await;
    let listed = harness
        .send(person.signed(get("/v1/accounts/passkeys")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body[0]["credential_id"], credential_id);

    let (ceremony, credential) = authenticator
        .assert(&harness, &person, &credential_id)
        .await;
    let finish = json!({ "ceremony": ceremony, "credential": credential });
    let started = harness
        .send(person.anonymous(post(
            "/v1/accounts/passkeys/authentication/finish",
            finish.clone(),
        )))
        .await
        .expect(StatusCode::OK);
    let signed = in_browser(
        &person,
        started
            .cookie(SESSION_COOKIE)
            .expect("a browser gets a session"),
    );
    let session = harness
        .send(signed.signed(get("/v1/accounts/session")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(session.body["method"], "passkey");
    harness
        .send(person.anonymous(post("/v1/accounts/passkeys/authentication/finish", finish)))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accounts.ceremony_invalid",
        );
    let me = harness
        .send(signed.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["passkeys"], 1);
}

#[tokio::test]
async fn a_passkey_answer_that_was_tampered_with_signs_nobody_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let mut authenticator = Authenticator::new();
    let credential_id = authenticator.register(&harness, &person).await;
    let (ceremony, mut credential) = authenticator
        .assert(&harness, &person, &credential_id)
        .await;
    credential.response.signature[8] ^= 1;
    let finish = json!({ "ceremony": ceremony, "credential": credential });
    harness
        .send(person.anonymous(post("/v1/accounts/passkeys/authentication/finish", finish)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "accounts.passkey_refused");

    let other = harness.person().await;
    let (ceremony, mut credential) = authenticator
        .assert(&harness, &person, &credential_id)
        .await;
    credential.response.user_handle = Some(other.user.0.as_bytes().to_vec());
    let finish = json!({ "ceremony": ceremony, "credential": credential });
    harness
        .send(person.anonymous(post("/v1/accounts/passkeys/authentication/finish", finish)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "accounts.passkey_refused");
}

#[tokio::test]
async fn a_passkey_ceremony_finishes_only_for_whoever_began_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let started = harness
        .send(person.signed(post("/v1/accounts/passkeys/registration/start", json!({}))))
        .await
        .expect(StatusCode::OK);
    let options: CreationChallengeResponse =
        serde_json::from_value(started.body["options"].clone()).unwrap();
    let credential = Authenticator::new()
        .soft
        .do_registration(Url::parse(ORIGIN).unwrap(), options)
        .unwrap();
    let finish =
        json!({ "ceremony": started.body["ceremony"], "name": "Phone", "credential": credential });
    harness
        .send(other.signed(post(
            "/v1/accounts/passkeys/registration/finish",
            finish.clone(),
        )))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    harness
        .send(person.signed(post("/v1/accounts/passkeys/registration/finish", finish)))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accounts.ceremony_invalid",
        );
    harness
        .send(person.anonymous(post("/v1/accounts/passkeys/registration/start", json!({}))))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_removed_passkey_takes_its_wrap_with_it_and_signs_nobody_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let mut authenticator = Authenticator::new();
    let credential_id = authenticator.register(&harness, &person).await;
    harness
        .send(person.signed(put("/v1/accounts/keys", keys("k1"))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let wrap = json!({ "key_id": "k1", "wrapped_by_prf": "cHJm" });
    harness
        .send(person.signed(put(
            &format!("/v1/accounts/keys/passkeys/{credential_id}"),
            wrap,
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness
        .send(person.signed(get("/v1/accounts/keys")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        read.body["passkey_wraps"][&credential_id]["wrapped_by_prf"],
        "cHJm"
    );

    let path = format!("/v1/accounts/passkeys/{credential_id}");
    go_stale(&harness, &person).await;
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
    let person = in_browser(&person, another_browser(&harness, &person).await);
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(delete("/v1/accounts/passkeys/not*base64")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let read = harness
        .send(person.signed(get("/v1/accounts/keys")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["passkey_wraps"], json!({}));

    let (ceremony, credential) = authenticator
        .assert(&harness, &person, &credential_id)
        .await;
    let finish = json!({ "ceremony": ceremony, "credential": credential });
    harness
        .send(person.anonymous(post("/v1/accounts/passkeys/authentication/finish", finish)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "accounts.passkey_refused");
}

#[tokio::test]
async fn sessions_are_listed_ended_and_signed_out() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let other = in_browser(&person, another_browser(&harness, &person).await);
    let current = harness
        .send(person.signed(get("/v1/accounts/session")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(current.body["current"], true);
    assert_eq!(current.body["method"], "email_link");
    let listed = harness
        .send(person.signed(get("/v1/accounts/sessions")))
        .await
        .expect(StatusCode::OK);
    let sessions = listed.body.as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    let elsewhere = sessions
        .iter()
        .find(|session| session["current"] == false)
        .unwrap()["session_id"]
        .as_str()
        .unwrap();

    let stranger = harness.person().await;
    let path = format!("/v1/accounts/sessions/{elsewhere}");
    harness
        .send(stranger.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(other.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(other.signed(get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");

    let out = harness
        .send(person.signed(delete("/v1/accounts/session")))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(out.cookie(SESSION_COOKIE).as_deref(), Some(""));
    harness
        .send(person.signed(get("/v1/accounts/session")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn the_space_settings_are_replaced_when_they_are_well_formed() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let settings = json!({
        "kind": "business", "home_currency": "EUR", "jurisdiction": "DE", "cost_method": "fifo",
        "printing_rule": { "prefer": "cheapest" },
    });
    let saved = harness
        .send(person.signed(put("/v1/accounts/space", settings.clone())))
        .await
        .expect(StatusCode::OK);
    assert_eq!(saved.body, settings);
    let me = harness.send(person.signed(get("/v1/accounts/me"))).await;
    assert_eq!(me.body["space"], settings);
    for (field, wrong) in [
        ("home_currency", json!("eur")),
        ("jurisdiction", json!("DEU")),
        ("kind", json!("club")),
    ] {
        let mut body = settings.clone();
        body[field] = wrong;
        let refused = harness
            .send(person.signed(put("/v1/accounts/space", body)))
            .await;
        let refused = refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
        assert_eq!(refused.body["params"]["field"], field);
    }
    harness
        .send(Person::stranger().anonymous(put("/v1/accounts/space", settings)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn an_address_changes_when_the_link_to_it_is_opened_by_its_owner() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let new = format!("new-{}", person.email);
    let asked = harness
        .send(person.signed(post(
            "/v1/accounts/email",
            json!({ "email": new.to_uppercase() }),
        )))
        .await
        .expect(StatusCode::ACCEPTED);
    let token = harness.emailed_token(&new);
    let redeem = |who: &Person| {
        post("/v1/accounts/email-links/redeem", json!({ "token": token }))
            .header("cookie", &both_cookies(&who.session, &binder(&asked)))
    };
    harness
        .send(other.anonymous(redeem(&other)))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");

    let asked = harness
        .send(person.signed(post("/v1/accounts/email", json!({ "email": new }))))
        .await;
    let token = harness.emailed_token(&new);
    let redeem = post("/v1/accounts/email-links/redeem", json!({ "token": token }))
        .header("cookie", &both_cookies(&person.session, &binder(&asked)));
    harness
        .send(person.anonymous(redeem))
        .await
        .expect(StatusCode::NO_CONTENT);
    let me = harness.send(person.signed(get("/v1/accounts/me"))).await;
    assert_eq!(me.body["email"], new);

    let asked = harness
        .send(other.signed(post("/v1/accounts/email", json!({ "email": new }))))
        .await;
    let redeem = post(
        "/v1/accounts/email-links/redeem",
        json!({ "token": harness.emailed_token(&new) }),
    )
    .header("cookie", &both_cookies(&other.session, &binder(&asked)));
    harness
        .send(other.anonymous(redeem))
        .await
        .refused(StatusCode::CONFLICT, "accounts.email_taken");

    go_stale(&harness, &other).await;
    harness
        .send(other.signed(post(
            "/v1/accounts/email",
            json!({ "email": "later@riffle.test" }),
        )))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
}

#[tokio::test]
async fn a_token_does_what_its_scopes_allow_and_nothing_in_accounts() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let made = harness
        .send(person.signed(post(
            "/v1/accounts/tokens",
            json!({ "name": "Deck tool", "scopes": ["social:read"] }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let secret = made.body["secret"].as_str().unwrap();
    assert!(secret.starts_with("rfp"));
    let listed = harness
        .send(person.signed(get("/v1/accounts/tokens")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body[0]["token_id"], made.body["token_id"]);
    assert!(listed.body[0].get("secret").is_none());

    harness
        .send(person.bearing(secret, get("/v1/social/following")))
        .await
        .expect(StatusCode::OK);
    let other = harness.person().await;
    let refused = harness
        .send(person.bearing(
            secret,
            put(&format!("/v1/social/follows/{}", other.user), json!(null)),
        ))
        .await
        .refused(StatusCode::FORBIDDEN, "request.scope_required");
    assert_eq!(refused.body["params"]["scope"], "social:write");
    harness
        .send(person.bearing(secret, get("/v1/notifications")))
        .await
        .refused(StatusCode::FORBIDDEN, "request.scope_required");
    harness
        .send(person.bearing(secret, get("/v1/accounts/me")))
        .await
        .refused(StatusCode::FORBIDDEN, "request.session_required");

    let log = harness
        .send(person.signed(get("/v1/accounts/access-log")))
        .await
        .expect(StatusCode::OK);
    let entry = &log.body["items"][0];
    assert_eq!(
        (entry["actor"].clone(), entry["actor_id"].clone()),
        (json!("token"), made.body["token_id"].clone())
    );
    assert_eq!(entry["action"], "GET /v1/social/following");

    let path = format!(
        "/v1/accounts/tokens/{}",
        made.body["token_id"].as_str().unwrap()
    );
    harness
        .send(other.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.bearing(secret, get("/v1/social/following")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    harness
        .send(person.bearing("rfp_never-issued", get("/v1/social/following")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
}

#[tokio::test]
async fn a_token_is_made_only_with_known_scopes_a_bounded_life_and_a_fresh_sign_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let make = |body: Value| person.signed(post("/v1/accounts/tokens", body));
    for (body, field) in [
        (
            json!({ "name": "t", "scopes": ["accounts:read"] }),
            "scopes",
        ),
        (json!({ "name": "t", "scopes": [] }), "scopes"),
        (
            json!({ "name": "t", "scopes": ["social:read"], "expires_in_days": 400 }),
            "expires_in_days",
        ),
        (json!({ "name": " ", "scopes": ["social:read"] }), "name"),
    ] {
        let refused = harness
            .send(make(body))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
        assert_eq!(refused.body["params"]["field"], field);
    }
    go_stale(&harness, &person).await;
    harness
        .send(make(json!({ "name": "t", "scopes": ["social:read"] })))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
}

#[tokio::test]
async fn a_consent_is_given_once_listed_and_taken_back() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let grant = |version: &str| {
        person.signed(post(
            "/v1/accounts/consents",
            json!({ "purpose": "share_with_riffle:lists", "text_version": version }),
        ))
    };
    let first = harness.send(grant("2026-12")).await.expect(StatusCode::OK);
    let again = harness.send(grant("2026-12")).await.expect(StatusCode::OK);
    assert_eq!(
        (
            again.body["consent_id"].clone(),
            again.body["granted_at"].clone()
        ),
        (
            first.body["consent_id"].clone(),
            first.body["granted_at"].clone()
        )
    );
    assert!(
        harness
            .service
            .accounts
            .has_consent(person.user, "share_with_riffle:lists")
            .await
            .unwrap()
    );

    // Sharing names the kind of data it shares, one switch at a time.
    for purpose in [
        "marketing",
        "share_with_riffle",
        "share_with_riffle:everything",
    ] {
        harness
            .send(person.signed(post(
                "/v1/accounts/consents",
                json!({ "purpose": purpose, "text_version": "1" }),
            )))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.purpose_unknown");
    }
    harness
        .send(person.signed(delete("/v1/accounts/consents/share_with_riffle:lists")))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete("/v1/accounts/consents/share_with_riffle:lists")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert!(
        !harness
            .service
            .accounts
            .has_consent(person.user, "share_with_riffle:lists")
            .await
            .unwrap()
    );
    let listed = harness
        .send(person.signed(get("/v1/accounts/consents")))
        .await
        .expect(StatusCode::OK);
    assert!(listed.body[0]["revoked_at"].is_string());
}

fn keys(key_id: &str) -> Value {
    json!({
        "key_id": key_id, "wrapped_by_recovery": "d3JhcHBlZA", "recovery_wrapped_by_master": "cmVjb3Zlcnk",
        "public_key": "cHVibGlj",
    })
}

#[tokio::test]
async fn the_account_keys_are_stored_once_and_replaced_only_after_a_fresh_sign_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    harness
        .send(person.signed(get("/v1/accounts/keys")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let mut bad = keys("k1");
    bad["public_key"] = json!("not base64!");
    let refused = harness
        .send(person.signed(put("/v1/accounts/keys", bad)))
        .await;
    assert_eq!(
        refused
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "public_key"
    );
    let mut half = keys("k1");
    half["wrapped_by_passphrase"] = json!("cGFzcw");
    let refused = harness
        .send(person.signed(put("/v1/accounts/keys", half)))
        .await;
    assert_eq!(
        refused
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "kdf_params"
    );

    harness
        .send(person.signed(put("/v1/accounts/keys", keys("k1"))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness
        .send(person.signed(get("/v1/accounts/keys")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["key_id"], "k1");
    assert_eq!(read.body["passkey_wraps"], json!({}));
    let me = harness.send(person.signed(get("/v1/accounts/me"))).await;
    assert_eq!(me.body["has_keys"], true);

    go_stale(&harness, &person).await;
    harness
        .send(person.signed(put("/v1/accounts/keys", keys("k2"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
    let person = in_browser(&person, another_browser(&harness, &person).await);
    let mut with_passphrase = keys("k2");
    with_passphrase["wrapped_by_passphrase"] = json!("cGFzcw");
    with_passphrase["kdf_params"] = json!({ "algorithm": "argon2id", "memory_kib": 65536 });
    harness
        .send(person.signed(put("/v1/accounts/keys", with_passphrase.clone())))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness.send(person.signed(get("/v1/accounts/keys"))).await;
    assert_eq!(read.body["kdf_params"], with_passphrase["kdf_params"]);
    let events = harness
        .send(person.signed(get("/v1/accounts/security-events")))
        .await;
    let kinds: Vec<&str> = events.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|event| event["kind"].as_str())
        .collect();
    assert!(
        kinds.contains(&"keys_stored") && kinds.contains(&"keys_replaced"),
        "{kinds:?}"
    );
}

#[tokio::test]
async fn a_passkey_wrap_is_stored_only_for_a_passkey_of_ones_own() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let credential_id = Authenticator::new().register(&harness, &person).await;
    let wrap = json!({ "key_id": "k1", "wrapped_by_prf": "cHJm" });
    let path = format!("/v1/accounts/keys/passkeys/{credential_id}");
    harness
        .send(other.signed(put(&path, wrap.clone())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let unknown = format!(
        "/v1/accounts/keys/passkeys/{}",
        URL_SAFE_NO_PAD.encode([7u8; 32])
    );
    harness
        .send(person.signed(put(&unknown, wrap.clone())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let refused = harness
        .send(person.signed(put(&path, json!({ "key_id": "k1", "wrapped_by_prf": "" }))))
        .await;
    refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    harness
        .send(person.signed(put(&path, wrap)))
        .await
        .expect(StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_accounts_write_sent_again_with_its_key_is_done_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let keyed = |key: &str, call| person.signed(call).header(HEADER, key);
    let path = format!("/v1/accounts/spaces/{}/keys", person.user);
    let space_key = json!({ "key_id": "s1", "wrapped_by_master": "c3BhY2U" });

    // Without its key, the same key id sent again would be refused as a conflict.
    let first = harness
        .send(keyed("add-1", post(&path, space_key.clone())))
        .await
        .expect(StatusCode::CREATED);
    let again = harness
        .send(keyed("add-1", post(&path, space_key)))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(first.body, again.body);
    harness
        .send(keyed(
            "add-1",
            post(
                &path,
                json!({ "key_id": "s2", "wrapped_by_master": "c3BhY2U" }),
            ),
        ))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.idempotency_key_reused",
        );

    // Without its key, a revocation sent again would find nothing to revoke.
    let consent = json!({ "purpose": "miss_report", "text_version": "2026-12" });
    harness
        .send(person.signed(post("/v1/accounts/consents", consent)))
        .await
        .expect(StatusCode::OK);
    for _v in 0..2 {
        harness
            .send(keyed(
                "revoke-1",
                delete("/v1/accounts/consents/miss_report"),
            ))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
}

#[tokio::test]
async fn a_space_key_retires_the_one_before_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let path = format!("/v1/accounts/spaces/{}/keys", person.user);
    let empty = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(empty.body, json!([]));
    let key = |id: &str| json!({ "key_id": id, "wrapped_by_master": "c3BhY2U" });
    harness
        .send(person.signed(post(&path, key("s1"))))
        .await
        .expect(StatusCode::CREATED);
    let second = harness
        .send(person.signed(post(&path, key("s2"))))
        .await
        .expect(StatusCode::CREATED);
    assert!(second.body["retired_at"].is_null());
    harness
        .send(person.signed(post(&path, key("s1"))))
        .await
        .refused(StatusCode::CONFLICT, "accounts.key_exists");
    let listed = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    let listed = listed.body.as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed[0]["retired_at"].is_string() && listed[1]["retired_at"].is_null());

    harness
        .send(other.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(other.signed(post(&path, key("s3"))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(post(
            &path,
            json!({ "key_id": "s3", "wrapped_by_master": "!" }),
        )))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
}

#[tokio::test]
async fn a_new_device_is_let_in_or_refused_by_one_that_holds_the_key() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let ask = || {
        person.signed(post(
            "/v1/accounts/device-approvals",
            json!({ "new_device_public_key": "ZGV2aWNl" }),
        ))
    };
    let asked = harness.send(ask()).await.expect(StatusCode::CREATED);
    assert_eq!(asked.body["state"], "pending");
    let id = asked.body["request_id"].as_str().unwrap().to_owned();
    let waiting = harness
        .send(person.signed(get("/v1/accounts/device-approvals")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(waiting.body[0]["request_id"], id);

    let sealed = json!({ "sealed_master_key": "c2VhbGVk" });
    let approve = format!("/v1/accounts/device-approvals/{id}/approve");
    harness
        .send(other.signed(post(&approve, sealed.clone())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(other.signed(get(&format!("/v1/accounts/device-approvals/{id}"))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(post(&approve, json!({ "sealed_master_key": "" }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    let approved = harness
        .send(person.signed(post(&approve, sealed.clone())))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            approved.body["state"].clone(),
            approved.body["sealed_master_key"].clone()
        ),
        (json!("approved"), json!("c2VhbGVk"))
    );
    harness
        .send(person.signed(post(&approve, sealed.clone())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let read = harness
        .send(person.signed(get(&format!("/v1/accounts/device-approvals/{id}"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["sealed_master_key"], "c2VhbGVk");

    let refused_id = harness.send(ask()).await.body["request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = harness
        .send(person.signed(post(
            &format!("/v1/accounts/device-approvals/{refused_id}/refuse"),
            json!(null),
        )))
        .await
        .expect(StatusCode::OK);
    assert_eq!(refused.body["state"], "refused");

    let late_id = harness.send(ask()).await.body["request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    as_owner(
        &harness,
        "UPDATE accounts.device_approvals SET expires_at = now() - interval '1 second' WHERE request_id = $1",
        late_id.parse().unwrap(),
    )
    .await;
    let late = harness
        .send(person.signed(get(&format!("/v1/accounts/device-approvals/{late_id}"))))
        .await;
    assert_eq!(late.body["state"], "expired");
    let waiting = harness
        .send(person.signed(get("/v1/accounts/device-approvals")))
        .await;
    assert_eq!(waiting.body, json!([]));

    let fresh_id = harness.send(ask()).await.body["request_id"]
        .as_str()
        .unwrap()
        .to_owned();
    go_stale(&harness, &person).await;
    harness
        .send(person.signed(post(
            &format!("/v1/accounts/device-approvals/{fresh_id}/approve"),
            sealed,
        )))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
}

#[tokio::test]
async fn the_security_events_are_read_a_page_at_a_time_newest_first() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    for _v in 0..3 {
        harness
            .send(person.signed(post(
                "/v1/accounts/device-approvals",
                json!({ "new_device_public_key": "ZGV2aWNl" }),
            )))
            .await;
    }
    let first = harness
        .send(person.signed(get("/v1/accounts/security-events?page_size=2")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(first.body["items"].as_array().unwrap().len(), 2);
    let token = first.body["next_page_token"]
        .as_str()
        .expect("there is a next page");
    let second = harness
        .send(person.signed(get(&format!(
            "/v1/accounts/security-events?page_size=2&page_token={token}"
        ))))
        .await
        .expect(StatusCode::OK);
    let (newest, older) = (
        first.body["items"][1]["event_id"].as_i64().unwrap(),
        second.body["items"][0]["event_id"].as_i64().unwrap(),
    );
    assert!(older < newest, "{older} is not older than {newest}");
    assert_eq!(first.body["items"][0]["kind"], "device_asked");
    harness
        .send(person.signed(get("/v1/accounts/security-events?page_token=nonsense")))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.page_token_invalid",
        );
    harness
        .send(Person::stranger().anonymous(get("/v1/accounts/access-log")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn an_export_holds_every_area_and_needs_a_fresh_sign_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let export = harness
        .send(person.signed(post("/v1/accounts/export", json!(null))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            export.body["format"].clone(),
            export.body["version"].clone()
        ),
        (json!("riffle.account-export"), json!(1))
    );
    let areas: Vec<&String> = export.body["areas"].as_object().unwrap().keys().collect();
    assert_eq!(
        areas,
        [
            "accounts",
            "collection",
            "events",
            "lists",
            "market",
            "moderation",
            "notifications",
            "overlays",
            "play",
            "search",
            "social",
            "store",
            "trading"
        ]
    );
    assert_eq!(
        export.body["areas"]["accounts"]["account"]["email"],
        person.email
    );

    go_stale(&harness, &person).await;
    harness
        .send(person.signed(post("/v1/accounts/export", json!(null))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
}

#[tokio::test]
async fn erasure_leaves_only_a_dated_id_and_one_line_outside_the_database() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    harness
        .send(person.signed(put("/v1/accounts/keys", keys("k1"))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(post(
            "/v1/accounts/erasure",
            json!({ "email": "someone-else@riffle.test" }),
        )))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accounts.erasure_unconfirmed",
        );
    let erased = harness
        .send(person.signed(post(
            "/v1/accounts/erasure",
            json!({ "email": person.email.to_uppercase() }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(erased.cookie(SESSION_COOKIE).as_deref(), Some(""));
    harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");

    let mut admin = harness.database.admin().await;
    let (email, deleted): (Option<String>, bool) = sqlx::query_as(
        "SELECT email, deleted_at IS NOT NULL FROM accounts.users WHERE user_id = $1",
    )
    .bind(person.user.0)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!((email, deleted), (None, true));
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM accounts.sessions WHERE user_id = $1) \
              + (SELECT count(*) FROM accounts.account_keys WHERE user_id = $1) \
              + (SELECT count(*) FROM accounts.spaces WHERE owner_id = $1) \
              + (SELECT count(*) FROM accounts.security_events WHERE user_id = $1)",
    )
    .bind(person.user.0)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!(left, 0);

    let line = harness
        .erasure_log
        .get(&Path::from(format!("{}.json", person.user)))
        .await
        .expect("one line is logged");
    let line: Value = serde_json::from_slice(&line.bytes().await.unwrap()).unwrap();
    assert_eq!(line["user_id"], json!(person.user));
    assert_eq!(
        harness.service.accounts.reapply_erasures().await.unwrap(),
        0
    );

    sqlx::query("DELETE FROM accounts.erasures WHERE user_id = $1")
        .bind(person.user.0)
        .execute(&mut admin)
        .await
        .unwrap();
    sqlx::query("UPDATE accounts.users SET email = $2, deleted_at = NULL WHERE user_id = $1")
        .bind(person.user.0)
        .bind(&person.email)
        .execute(&mut admin)
        .await
        .unwrap();
    assert_eq!(
        harness.service.accounts.reapply_erasures().await.unwrap(),
        1
    );
    let email: Option<String> =
        sqlx::query_scalar("SELECT email FROM accounts.users WHERE user_id = $1")
            .bind(person.user.0)
            .fetch_one(&mut admin)
            .await
            .unwrap();
    assert_eq!(email, None);
}

#[tokio::test]
async fn erasure_needs_a_fresh_sign_in_and_a_session() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let erase = || post("/v1/accounts/erasure", json!({ "email": person.email }));
    harness
        .send(Person::stranger().anonymous(erase()))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    go_stale(&harness, &person).await;
    harness
        .send(person.signed(erase()))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
    harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn staff_routes_need_a_staff_account_signed_in_with_a_passkey() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (subject, plain) = (harness.person().await, harness.person().await);
    let path = format!("/v1/accounts/staff/users/{}", subject.user);
    harness
        .send(plain.signed(get(&path)))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    assert!(
        harness
            .service
            .accounts
            .set_staff(&plain.email, true)
            .await
            .unwrap()
    );
    harness
        .send(plain.signed(get(&path)))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");

    let staff = harness.staff().await;
    let read = harness
        .send(staff.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (read.body["user_id"].clone(), read.body["staff"].clone()),
        (json!(subject.user), json!(false))
    );
    assert!(read.body.get("email").is_none());
    let log = harness
        .send(subject.signed(get("/v1/accounts/access-log")))
        .await
        .expect(StatusCode::OK);
    let entry = &log.body["items"][0];
    assert_eq!(
        (entry["actor"].clone(), entry["actor_id"].clone()),
        (json!("staff"), json!(staff.user))
    );
    assert_eq!(entry["action"], "read account");

    let nobody = format!("/v1/accounts/staff/users/{}", uuid::Uuid::now_v7());
    harness
        .send(staff.signed(get(&nobody)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let close = format!("{path}/close");
    let closing = json!({ "reason": "Selling counterfeit cards." });
    harness
        .send(plain.signed(post(&close, closing.clone())))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    harness
        .send(staff.signed(post(&close, json!({ "reason": " " }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    let closure = harness
        .send(staff.signed(post(&close, closing.clone())))
        .await
        .expect(StatusCode::OK);
    assert!(closure.body["export_until"].is_string());
    harness
        .send(staff.signed(post(&close, closing)))
        .await
        .refused(StatusCode::CONFLICT, "accounts.already_closed");
    let told = harness
        .mail
        .last_to(&subject.email)
        .expect("the owner is emailed why");
    assert!(
        told.text.contains("Selling counterfeit cards."),
        "{}",
        told.text
    );
}

#[tokio::test]
async fn a_closed_account_is_hidden_from_others_at_once_exports_for_thirty_days_and_then_is_erased()
{
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let (subject, reader) = (harness.person().await, harness.person().await);
    write_profile(&harness, &subject, true, "Trades on Fridays.")
        .await
        .expect(StatusCode::OK);
    let shown = format!("/v1/social/profiles/{}", handle_of(&subject));
    for viewer in [
        Person::stranger().anonymous(get(&shown)),
        reader.signed(get(&shown)),
    ] {
        harness.send(viewer).await.expect(StatusCode::OK);
    }
    let path = format!("/v1/accounts/staff/users/{}", subject.user.0);
    harness
        .send(staff.signed(post(
            &format!("{path}/close"),
            json!({ "reason": "Selling counterfeit cards." }),
        )))
        .await
        .expect(StatusCode::OK);

    let me = harness
        .send(subject.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["closure"]["reason"], "Selling counterfeit cards.");
    let closed_at = time::OffsetDateTime::parse(
        me.body["closure"]["closed_at"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let export_until = time::OffsetDateTime::parse(
        me.body["closure"]["export_until"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    assert_eq!(export_until - closed_at, time::Duration::days(30));
    for viewer in [
        Person::stranger().anonymous(get(&shown)),
        reader.signed(get(&shown)),
    ] {
        harness
            .send(viewer)
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
    let mut admin = harness.database.admin().await;
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM social.profiles WHERE user_id = $1")
        .bind(subject.user.0)
        .fetch_one(&mut admin)
        .await
        .unwrap();
    assert_eq!(
        kept, 1,
        "what was public is hidden, not deleted, until the sweep"
    );
    harness
        .send(subject.signed(post("/v1/accounts/export", json!(null))))
        .await
        .expect(StatusCode::OK);
    harness
        .send(subject.signed(get("/v1/accounts/consents")))
        .await
        .refused(StatusCode::FORBIDDEN, "accounts.closed");

    harness.service.accounts.sweep().await.unwrap();
    harness
        .send(subject.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    sqlx::query(
        "UPDATE accounts.users SET erase_after = now() - interval '1 minute' WHERE user_id = $1",
    )
    .bind(subject.user.0)
    .execute(&mut admin)
    .await
    .expect("a closure's end can be set by the database's owner");
    harness.service.accounts.sweep().await.unwrap();
    harness
        .send(subject.signed(get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    let erased = harness
        .send(staff.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert!(erased.body["deleted_at"].is_string());
}

#[tokio::test]
async fn a_payment_the_provider_reports_marks_the_account_a_supporter_and_a_forged_one_does_not() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let support = |body: Value| person.signed(post("/v1/accounts/supporter/checkouts", body));
    harness
        .send(support(
            json!({ "plan": "supporter.forever", "amount": 300, "currency": "USD" }),
        ))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.support_invalid");
    let checkout = harness
        .send(support(
            json!({ "plan": "supporter.monthly", "amount": 300, "currency": "USD" }),
        ))
        .await
        .expect(StatusCode::CREATED);
    let checkout_id = checkout.body["checkout_id"].as_str().unwrap();
    assert!(
        checkout.body["url"]
            .as_str()
            .is_some_and(|url| url.contains(checkout_id))
    );

    let report = |message: &[u8], signature: &str| {
        Person::stranger()
            .anonymous(post_bytes("/v1/accounts/supporter/payments", message))
            .header("payment-signature", signature)
            .without("sec-fetch-site")
    };
    let forged = riffle_service_payments::StandIn::new("guessed").paid_message(checkout_id);
    harness
        .send(report(&forged.0, &forged.1))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.payment_unknown");
    let me = || person.signed(get("/v1/accounts/me"));
    assert_eq!(
        harness.send(me()).await.expect(StatusCode::OK).body["supporter"],
        false
    );

    let (message, signature) = harness.payments.paid_message(checkout_id);
    harness
        .send(report(&message, &signature))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(
        harness.send(me()).await.expect(StatusCode::OK).body["supporter"],
        true
    );
}

/// Where the outside app in these tests is sent back to: a native app's loopback address,
/// at whatever port it listens on this time.
const APP_ADDRESS: &str = "http://127.0.0.1/callback";
pub(crate) const APP_LISTENING: &str = "http://127.0.0.1:51004/callback";

/// Hand the accounts area the private sets of every area whose rows sync, as the binary
/// does. A service that was already handed them keeps what it has.
fn wire_private_sets(harness: &Harness) {
    let service = &harness.service;
    let synced: [&dyn Synced; 4] = [
        &service.market,
        &service.lists,
        &service.collection,
        &service.play,
    ];
    let sets: Vec<_> = synced
        .iter()
        .map(|area| (area.area(), area.entities()))
        .collect();
    service.accounts.wire_private_sets(&sets);
}

/// Read a reply the way the harness does.
async fn reply(response: axum::response::Response) -> Reply {
    let (parts, body) = response.into_parts();
    let bytes = body
        .collect()
        .await
        .expect("a reply can be read")
        .to_bytes();
    Reply {
        status: parts.status,
        headers: parts.headers,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

/// Send a form as an outside app does to the token and revocation endpoints: from no
/// browser, with its secret in an `Authorization: Basic` header if it was given one.
pub(crate) async fn send_form(
    harness: &Harness,
    path: &str,
    pairs: &[(&str, &str)],
    basic: Option<(&str, &str)>,
) -> Reply {
    let body = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish();
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header("user-agent", "outside-app (tests@riffle.test)")
        .header("accept", "application/json")
        .header("content-type", "application/x-www-form-urlencoded");
    if let Some((id, secret)) = basic {
        let credentials = STANDARD.encode(format!("{id}:{secret}"));
        request = request.header("authorization", format!("Basic {credentials}"));
    }
    let response = harness
        .routes
        .clone()
        .oneshot(request.body(AxumBody::from(body)).unwrap())
        .await
        .unwrap();
    reply(response).await
}

/// Read one of the documents served at the well-known addresses.
pub(crate) async fn well_known(harness: &Harness, path: &str) -> Value {
    let request = Request::builder()
        .uri(path)
        .body(AxumBody::empty())
        .unwrap();
    let response = harness
        .service
        .accounts
        .well_known()
        .oneshot(request)
        .await
        .unwrap();
    reply(response).await.expect(StatusCode::OK).body
}

/// Register an outside app as a public client, and return its id.
pub(crate) async fn register_app(harness: &Harness) -> String {
    let registration = json!({
        "redirect_uris": [APP_ADDRESS],
        "client_name": "Deck Doctor",
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
    });
    let registered = harness
        .send(Person::stranger().anonymous(post("/v1/accounts/oauth/clients", registration)))
        .await
        .expect(StatusCode::CREATED);
    assert!(registered.body.get("client_secret").is_none());
    registered.body["client_id"].as_str().unwrap().to_owned()
}

/// A code verifier of the app's own, different each time.
pub(crate) fn verifier() -> String {
    format!("verifier-{}", uuid::Uuid::now_v7())
}

/// The query of an app's request, as it puts it in the consent page's address.
pub(crate) fn asking(client_id: &str, scope: &str, verifier: &str) -> Vec<(&'static str, String)> {
    vec![
        ("response_type", "code".to_owned()),
        ("client_id", client_id.to_owned()),
        ("redirect_uri", APP_LISTENING.to_owned()),
        ("scope", scope.to_owned()),
        ("state", "kept-by-the-app".to_owned()),
        ("code_challenge", s256(verifier)),
        ("code_challenge_method", "S256".to_owned()),
    ]
}

fn query(pairs: &[(&str, String)]) -> String {
    form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

/// The person's answer to a request, as the consent page sends it.
fn answer(pairs: &[(&str, String)], approved: bool) -> Value {
    let mut decision: serde_json::Map<String, Value> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), json!(value)))
        .collect();
    decision.insert("approved".to_owned(), json!(approved));
    decision.insert("text_version".to_owned(), json!("2026-12"));
    Value::Object(decision)
}

/// One parameter of the address a person is sent back to the app with.
fn sent_back(redirect_to: &Value, name: &str) -> Option<String> {
    let address: Url = redirect_to.as_str()?.parse().ok()?;
    address
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// Have the person agree to an app's request, and return the code the app is sent back with.
pub(crate) async fn agreed(harness: &Harness, person: &Person, pairs: &[(&str, String)]) -> String {
    let decided = harness
        .send(person.signed(post(
            "/v1/accounts/oauth/authorization",
            answer(pairs, true),
        )))
        .await
        .expect(StatusCode::OK);
    sent_back(&decided.body["redirect_to"], "code").expect("the app is sent a code")
}

/// Trade a code for tokens, as a public client.
pub(crate) async fn trade(harness: &Harness, client_id: &str, code: &str, verifier: &str) -> Reply {
    let pairs = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", APP_LISTENING),
        ("code_verifier", verifier),
        ("client_id", client_id),
    ];
    send_form(harness, "/v1/accounts/oauth/token", &pairs, None).await
}

/// Give an app a grant end to end, and return the tokens it was given.
async fn granted(harness: &Harness, person: &Person, scope: &str) -> (String, Value) {
    let client_id = register_app(harness).await;
    let verifier = verifier();
    let code = agreed(harness, person, &asking(&client_id, scope, &verifier)).await;
    let tokens = trade(harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::OK);
    (client_id, tokens.body)
}

/// Trade an app's refresh token for the next pair.
async fn refresh_app(harness: &Harness, client_id: &str, refresh_token: &Value) -> Reply {
    let pairs = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.as_str().unwrap()),
        ("client_id", client_id),
    ];
    send_form(harness, "/v1/accounts/oauth/token", &pairs, None).await
}

pub(crate) fn bearer(tokens: &Value) -> &str {
    tokens["access_token"].as_str().unwrap()
}

#[tokio::test]
async fn the_authorization_server_and_its_resources_describe_themselves() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let server = well_known(&harness, "/.well-known/oauth-authorization-server").await;
    assert_eq!(server["issuer"], ORIGIN);
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(server["response_types_supported"], json!(["code"]));
    assert_eq!(
        server["grant_types_supported"],
        json!(["authorization_code", "refresh_token"])
    );
    assert_eq!(
        server["authorization_endpoint"],
        format!("{ORIGIN}/oauth/authorize")
    );
    assert_eq!(
        server["token_endpoint"],
        format!("{ORIGIN}/v1/accounts/oauth/token")
    );
    assert!(
        server["scopes_supported"]
            .as_array()
            .unwrap()
            .contains(&json!("lists:read"))
    );
    let resource = well_known(&harness, "/.well-known/oauth-protected-resource/mcp").await;
    assert_eq!(resource["resource"], format!("{ORIGIN}/mcp"));
    assert_eq!(resource["authorization_servers"], json!([ORIGIN]));
}

#[tokio::test]
async fn an_app_registers_only_the_code_flow_and_addresses_it_owns() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let register = |metadata: Value| {
        harness.send(Person::stranger().anonymous(post("/v1/accounts/oauth/clients", metadata)))
    };
    for (metadata, error) in [
        (
            json!({ "redirect_uris": ["http://app.example/callback"] }),
            "invalid_redirect_uri",
        ),
        (json!({ "redirect_uris": [] }), "invalid_redirect_uri"),
        (
            json!({ "redirect_uris": [APP_ADDRESS], "grant_types": ["implicit"] }),
            "invalid_client_metadata",
        ),
        (
            json!({ "redirect_uris": [APP_ADDRESS], "grant_types": ["password"] }),
            "invalid_client_metadata",
        ),
        (
            json!({ "redirect_uris": [APP_ADDRESS], "response_types": ["token"] }),
            "invalid_client_metadata",
        ),
    ] {
        let refused = register(metadata).await.expect(StatusCode::BAD_REQUEST);
        assert_eq!(refused.body["error"], error);
    }

    // With no method named, an app is confidential, and is shown its secret once.
    let confidential = register(json!({ "redirect_uris": ["https://app.example/callback"] }))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(
        confidential.body["token_endpoint_auth_method"],
        "client_secret_basic"
    );
    assert_eq!(confidential.body["client_secret_expires_at"], 0);
    assert_eq!(
        confidential.headers["cache-control"], "no-store",
        "a secret is never cached"
    );
}

#[tokio::test]
async fn an_app_is_granted_access_by_a_code_and_pkce_and_its_tokens_rotate() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let client_id = register_app(&harness).await;
    let verifier = verifier();
    let pairs = asking(&client_id, "lists:read", &verifier);

    let path = format!("/v1/accounts/oauth/authorization?{}", query(&pairs));
    harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    let view = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(view.body["client"]["name"], "Deck Doctor");
    assert_eq!(view.body["redirect_uri"], APP_LISTENING);
    assert_eq!(view.body["resource"], format!("{ORIGIN}/v1"));
    assert_eq!(view.body["scopes"][0]["area"], "lists");
    assert_eq!(view.body["granted"], false);

    let decided = harness
        .send(person.signed(post(
            "/v1/accounts/oauth/authorization",
            answer(&pairs, true),
        )))
        .await
        .expect(StatusCode::OK);
    assert!(
        decided.body["redirect_to"]
            .as_str()
            .unwrap()
            .starts_with(APP_LISTENING)
    );
    let sent_to = &decided.body["redirect_to"];
    assert_eq!(
        sent_back(sent_to, "state").as_deref(),
        Some("kept-by-the-app")
    );
    assert_eq!(sent_back(sent_to, "iss").as_deref(), Some(ORIGIN));
    let code = sent_back(sent_to, "code").unwrap();

    let issued = trade(&harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::OK);
    assert_eq!(issued.headers["cache-control"], "no-store");
    assert_eq!(issued.body["token_type"], "Bearer");
    assert_eq!(issued.body["scope"], "lists:read");
    assert_eq!(issued.body["expires_in"], 900);
    harness
        .send(person.bearing(bearer(&issued.body), get("/v1/lists/public?game=mtg")))
        .await
        .expect(StatusCode::OK);
    harness
        .send(person.bearing(bearer(&issued.body), get("/v1/accounts/me")))
        .await
        .refused(StatusCode::FORBIDDEN, "request.session_required");

    let next = refresh_app(&harness, &client_id, &issued.body["refresh_token"])
        .await
        .expect(StatusCode::OK);
    assert_ne!(next.body["refresh_token"], issued.body["refresh_token"]);
    harness
        .send(person.bearing(bearer(&issued.body), get("/v1/lists/public?game=mtg")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    harness
        .send(person.bearing(bearer(&next.body), get("/v1/lists/public?game=mtg")))
        .await
        .expect(StatusCode::OK);

    // A refresh token sent again ends the session, so the copy and the original both stop.
    let reused = refresh_app(&harness, &client_id, &issued.body["refresh_token"])
        .await
        .expect(StatusCode::BAD_REQUEST);
    assert_eq!(reused.body["error"], "invalid_grant");
    harness
        .send(person.bearing(bearer(&next.body), get("/v1/lists/public?game=mtg")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    let events = harness
        .send(person.signed(get("/v1/accounts/security-events")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(events.body["items"][0]["kind"], "refresh_reused");
}

#[tokio::test]
async fn a_code_works_once_for_a_minute_with_its_verifier_and_its_client() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let client_id = register_app(&harness).await;
    let other_app = register_app(&harness).await;
    let verifier = verifier();
    let code = agreed(
        &harness,
        &person,
        &asking(&client_id, "lists:read", &verifier),
    )
    .await;

    for (client, presented) in [
        (
            client_id.as_str(),
            "a-verifier-the-app-never-made-up-for-this-code",
        ),
        (other_app.as_str(), verifier.as_str()),
    ] {
        let refused = trade(&harness, client, &code, presented)
            .await
            .expect(StatusCode::BAD_REQUEST);
        assert_eq!(refused.body["error"], "invalid_grant");
    }
    let first = trade(&harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::OK);
    let again = trade(&harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::BAD_REQUEST);
    assert_eq!(again.body["error"], "invalid_grant");
    harness
        .send(person.bearing(bearer(&first.body), get("/v1/lists/public?game=mtg")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");

    let verifier = self::verifier();
    let late = agreed(
        &harness,
        &person,
        &asking(&client_id, "lists:read", &verifier),
    )
    .await;
    as_owner(
        &harness,
        "UPDATE accounts.authorization_codes SET expires_at = now() - interval '1 second' WHERE user_id = $1",
        person.user.0,
    )
    .await;
    let refused = trade(&harness, &client_id, &late, &verifier)
        .await
        .expect(StatusCode::BAD_REQUEST);
    assert_eq!(refused.body["error"], "invalid_grant");
}

#[tokio::test]
async fn a_request_with_a_fault_goes_back_to_the_app_or_nowhere() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let client_id = register_app(&harness).await;
    let verifier = verifier();
    let read = |pairs: Vec<(&'static str, String)>| {
        let path = format!("/v1/accounts/oauth/authorization?{}", query(&pairs));
        harness.send(person.signed(get(&path)))
    };
    let changed = |name: &'static str, value: &str| {
        let mut pairs = asking(&client_id, "lists:read", &verifier);
        pairs.retain(|(kept, _)| *kept != name);
        if !value.is_empty() {
            pairs.push((name, value.to_owned()));
        }
        pairs
    };

    // An unknown app, or an address it did not register, is never sent anywhere.
    read(changed("client_id", "rfgi_nobody")).await.refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "accounts.oauth_client_unknown",
    );
    for address in [
        "https://attacker.example/callback",
        "http://127.0.0.1:51004/callback/elsewhere",
    ] {
        read(changed("redirect_uri", address)).await.refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accounts.oauth_redirect_unregistered",
        );
    }

    // Anything else goes back to the app, with the state it sent.
    for (pairs, error) in [
        (
            changed("response_type", "token"),
            "unsupported_response_type",
        ),
        (changed("code_challenge_method", "plain"), "invalid_request"),
        (changed("code_challenge", ""), "invalid_request"),
        (changed("scope", "accounts:read"), "invalid_scope"),
        (changed("scope", ""), "invalid_scope"),
        (
            changed("resource", "https://elsewhere.example/"),
            "invalid_target",
        ),
    ] {
        let refused = read(pairs).await.refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "accounts.oauth_request_refused",
        );
        let sent_to = &refused.body["params"]["redirect_to"];
        assert_eq!(sent_back(sent_to, "error").as_deref(), Some(error));
        assert_eq!(
            sent_back(sent_to, "state").as_deref(),
            Some("kept-by-the-app")
        );
    }

    let denied = harness
        .send(person.signed(post(
            "/v1/accounts/oauth/authorization",
            answer(&asking(&client_id, "lists:read", &verifier), false),
        )))
        .await
        .expect(StatusCode::OK);
    let sent_to = &denied.body["redirect_to"];
    assert_eq!(
        sent_back(sent_to, "error").as_deref(),
        Some("access_denied")
    );
    assert_eq!(sent_back(sent_to, "code"), None);

    go_stale(&harness, &person).await;
    harness
        .send(person.signed(post(
            "/v1/accounts/oauth/authorization",
            answer(&asking(&client_id, "lists:read", &verifier), true),
        )))
        .await
        .refused(StatusCode::FORBIDDEN, "request.reauthentication_required");
}

#[tokio::test]
async fn a_grant_to_read_lists_can_neither_write_them_nor_read_the_collection() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let (_, tokens) = granted(&harness, &person, "lists:read").await;
    let token = bearer(&tokens);
    harness
        .send(person.bearing(token, get("/v1/lists/public?game=mtg")))
        .await
        .expect(StatusCode::OK);
    let refused = harness
        .send(person.bearing(token, post("/v1/lists/own/burn/links", json!(null))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.scope_required");
    assert_eq!(refused.body["params"]["scope"], "lists:write");
    let challenge = refused.headers["www-authenticate"].to_str().unwrap();
    assert!(
        challenge.contains("error=\"insufficient_scope\"") && challenge.contains("lists:write"),
        "{challenge}"
    );
    harness
        .send(person.bearing(token, get("/v1/collection/holdings")))
        .await
        .refused(StatusCode::FORBIDDEN, "request.scope_required");
}

#[tokio::test]
async fn every_use_of_a_grant_is_in_the_access_log_and_a_revoked_grant_is_refused_at_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let (_, tokens) = granted(&harness, &person, "lists:read").await;
    harness
        .send(person.bearing(bearer(&tokens), get("/v1/lists/public?game=mtg")))
        .await
        .expect(StatusCode::OK);

    let grants = harness
        .send(person.signed(get("/v1/accounts/grants")))
        .await
        .expect(StatusCode::OK);
    let grant = &grants.body[0];
    assert_eq!(grant["client_name"], "Deck Doctor");
    assert_eq!(grant["scopes"], json!(["lists:read"]));
    let log = harness
        .send(person.signed(get("/v1/accounts/access-log")))
        .await
        .expect(StatusCode::OK);
    let entry = &log.body["items"][0];
    assert_eq!(
        (entry["actor"].clone(), entry["actor_id"].clone()),
        (json!("app"), grant["grant_id"].clone())
    );
    assert_eq!(entry["action"], "GET /v1/lists/public");

    let path = format!(
        "/v1/accounts/grants/{}",
        grant["grant_id"].as_str().unwrap()
    );
    let stranger = harness.person().await;
    harness
        .send(stranger.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.bearing(bearer(&tokens), get("/v1/lists/public?game=mtg")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    let client_id = grant["client_id"].as_str().unwrap();
    let refreshed = refresh_app(&harness, client_id, &tokens["refresh_token"])
        .await
        .expect(StatusCode::BAD_REQUEST);
    assert_eq!(refreshed.body["error"], "invalid_grant");
    let listed = harness
        .send(person.signed(get("/v1/accounts/grants")))
        .await
        .expect(StatusCode::OK);
    assert!(listed.body[0]["revoked_at"].is_string());
}

#[tokio::test]
async fn a_grant_to_read_a_private_set_records_the_consent_before_any_token_exists() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    wire_private_sets(&harness);
    let person = harness.person().await;
    let client_id = register_app(&harness).await;
    let verifier = verifier();
    let pairs = asking(&client_id, "collection:read lists:write", &verifier);
    let path = format!("/v1/accounts/oauth/authorization?{}", query(&pairs));
    let view = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    let reading = &view.body["scopes"][0];
    assert_eq!(reading["scope"], "collection:read");
    assert!(
        reading["readable"]
            .as_array()
            .unwrap()
            .contains(&json!("holdings"))
    );
    assert_eq!(view.body["scopes"][1]["readable"], json!([]));

    let readable = async |set: &str| {
        let purpose = format!("server_readable:{set}");
        harness
            .service
            .accounts
            .has_consent(person.user, &purpose)
            .await
    };
    assert!(!readable("holdings").await.unwrap());
    let code = agreed(&harness, &person, &pairs).await;
    assert!(readable("holdings").await.unwrap());
    assert!(!readable("lists").await.unwrap(), "writing reads nothing");
    trade(&harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn revoking_a_grant_ends_what_it_alone_made_readable() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    wire_private_sets(&harness);
    let person = harness.person().await;
    let readable = async || {
        harness
            .service
            .accounts
            .has_consent(person.user, "server_readable:holdings")
            .await
            .unwrap()
    };
    let revoke_newest = async || {
        let grants = harness
            .send(person.signed(get("/v1/accounts/grants")))
            .await
            .expect(StatusCode::OK);
        let newest = grants
            .body
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|grant| grant["revoked_at"].is_null())
            .expect("a grant in force")["grant_id"]
            .as_str()
            .unwrap()
            .to_owned();
        harness
            .send(person.signed(delete(&format!("/v1/accounts/grants/{newest}"))))
            .await
            .expect(StatusCode::NO_CONTENT);
    };

    granted(&harness, &person, "collection:read").await;
    granted(&harness, &person, "collection:read").await;
    revoke_newest().await;
    assert!(readable().await, "the other app still reads the set");
    revoke_newest().await;
    assert!(
        !readable().await,
        "no one reads it once both apps are revoked"
    );

    harness
        .send(person.signed(post(
            "/v1/accounts/consents",
            json!({ "purpose": "server_readable:holdings", "text_version": "2026-12" }),
        )))
        .await
        .expect(StatusCode::OK);
    granted(&harness, &person, "collection:read").await;
    revoke_newest().await;
    assert!(readable().await, "the user's own agreement stands");
}

#[tokio::test]
async fn an_app_is_shown_unverified_until_staff_check_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, staff) = (harness.person().await, harness.staff().await);
    let client_id = register_app(&harness).await;
    let pairs = asking(&client_id, "lists:read", &verifier());
    let path = format!("/v1/accounts/oauth/authorization?{}", query(&pairs));
    let view = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(view.body["client"]["verified"], false);

    let verification = format!("/v1/accounts/staff/clients/{client_id}/verification");
    harness
        .send(person.signed(put(&verification, json!({ "verified": true }))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    harness
        .send(staff.signed(put(&verification, json!({ "verified": true }))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let view = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(view.body["client"]["verified"], true);
    harness
        .send(staff.signed(put(
            "/v1/accounts/staff/clients/rfgi_nobody/verification",
            json!({ "verified": true }),
        )))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn an_apps_refresh_chain_ends_with_the_session_limits() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    for limit in ["idle_until", "expires_at"] {
        let (client_id, tokens) = granted(&harness, &person, "lists:read").await;
        let mut admin = harness.database.admin().await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE accounts.sessions SET {limit} = now() - interval '1 second' \
             WHERE user_id = $1 AND kind = 'app'"
        )))
        .bind(person.user.0)
        .execute(&mut admin)
        .await
        .unwrap();
        let refreshed = refresh_app(&harness, &client_id, &tokens["refresh_token"])
            .await
            .expect(StatusCode::BAD_REQUEST);
        assert_eq!(refreshed.body["error"], "invalid_grant", "{limit}");
    }
}

#[tokio::test]
async fn a_token_works_only_for_the_resource_it_was_issued_for() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let client_id = register_app(&harness).await;
    let verifier = verifier();
    let mut pairs = asking(&client_id, "lists:read", &verifier);
    pairs.push(("resource", format!("{ORIGIN}/mcp")));
    let code = agreed(&harness, &person, &pairs).await;
    let tokens = trade(&harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::OK);
    let refused = harness
        .send(person.bearing(bearer(&tokens.body), get("/v1/lists/public?game=mtg")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
    let challenge = refused.headers["www-authenticate"].to_str().unwrap();
    assert!(
        challenge.contains("error=\"invalid_token\"")
            && challenge.contains(&format!(
                "resource_metadata=\"{ORIGIN}/.well-known/oauth-protected-resource/v1\""
            )),
        "{challenge}"
    );
}

#[tokio::test]
async fn a_confidential_app_proves_itself_by_its_secret_and_revokes_its_own_tokens() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let registered = harness
        .send(Person::stranger().anonymous(post(
            "/v1/accounts/oauth/clients",
            json!({ "redirect_uris": [APP_ADDRESS], "client_name": "Price Watch" }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let client_id = registered.body["client_id"].as_str().unwrap();
    let secret = registered.body["client_secret"].as_str().unwrap();
    let verifier = verifier();
    let code = agreed(
        &harness,
        &person,
        &asking(client_id, "lists:read", &verifier),
    )
    .await;
    let exchange = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", APP_LISTENING),
        ("code_verifier", verifier.as_str()),
    ];

    let unproved = send_form(
        &harness,
        "/v1/accounts/oauth/token",
        &[exchange.as_slice(), &[("client_id", client_id)]].concat(),
        None,
    )
    .await
    .expect(StatusCode::UNAUTHORIZED);
    assert_eq!(unproved.body["error"], "invalid_client");
    assert!(unproved.headers.contains_key("www-authenticate"));
    send_form(
        &harness,
        "/v1/accounts/oauth/token",
        &exchange,
        Some((client_id, "rfgs_guessed")),
    )
    .await
    .expect(StatusCode::UNAUTHORIZED);
    let tokens = send_form(
        &harness,
        "/v1/accounts/oauth/token",
        &exchange,
        Some((client_id, secret)),
    )
    .await
    .expect(StatusCode::OK);

    for token in ["rfga_never-issued", bearer(&tokens.body)] {
        send_form(
            &harness,
            "/v1/accounts/oauth/revocation",
            &[("token", token)],
            Some((client_id, secret)),
        )
        .await
        .expect(StatusCode::OK);
    }
    harness
        .send(person.bearing(bearer(&tokens.body), get("/v1/lists/public?game=mtg")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.credential_invalid");
}

#[tokio::test]
async fn a_payment_report_signed_too_long_ago_is_not_read() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let checkout = harness
        .send(person.signed(post(
            "/v1/accounts/supporter/checkouts",
            json!({ "plan": "supporter.once", "amount": 500, "currency": "USD" }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let checkout_id = checkout.body["checkout_id"].as_str().unwrap();
    let an_hour_ago = SystemTime::now() - Duration::from_secs(3600);
    let (message, signature) = harness.payments.paid_message_at(checkout_id, an_hour_ago);
    harness
        .send(
            Person::stranger()
                .anonymous(post_bytes("/v1/accounts/supporter/payments", &message))
                .header("payment-signature", &signature)
                .without("sec-fetch-site"),
        )
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "accounts.payment_unknown");
    let me = harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["supporter"], false);
}

/// Melee as a players release gives it: a source whose handles a claim can be verified against.
const MELEE: (&str, bool, &str, &str, &[&str]) = (
    "melee",
    true,
    "https://melee.gg/Profile/Index/{handle}",
    "Melee",
    &["mtg", "fab"],
);

#[tokio::test]
async fn a_claimed_handle_is_hidden_at_once_and_verified_only_by_its_code_on_its_profile() {
    let Some(harness) = Harness::alone("handle_claims").await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let claim = |source: &str, handle: &str| {
        post(
            "/v1/accounts/handles",
            json!({ "source": source, "handle": handle }),
        )
    };
    for (source, handle) in [
        ("Melee", "SamRivera"),
        ("melee", ""),
        ("melee", "Sam\nRivera"),
    ] {
        harness
            .send(person.signed(claim(source, handle)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    }
    let claimed = harness
        .send(person.signed(claim("melee", "SamRivera")))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(claimed.body["state"], "hidden", "hiding is trusted at once");
    let proof = claimed.body["proof"].as_str().unwrap().to_owned();
    let again = harness
        .send(person.signed(claim("melee", "SamRivera")))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(again.body["claim_id"], claimed.body["claim_id"]);

    let claim_id = claimed.body["claim_id"].as_str().unwrap();
    let verify = || {
        post(
            &format!("/v1/accounts/handles/{claim_id}/verification"),
            json!(null),
        )
    };
    harness
        .send(other.signed(verify()))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness.send(person.signed(verify())).await.refused(
        StatusCode::SERVICE_UNAVAILABLE,
        "accounts.handle_unverifiable",
    );
    let players = release::players(
        &release::version(0),
        &[],
        &[MELEE, ("mtgo", true, "", "Magic Online", &["mtg"])],
    )
    .await;
    harness
        .service
        .accounts
        .load_players(&release::bucket(&players), None)
        .await
        .expect("the players release loads");
    let unpaged = harness
        .send(person.signed(claim("mtgo", "SamRivera")))
        .await
        .expect(StatusCode::CREATED);
    let unpaged = unpaged.body["claim_id"].as_str().unwrap();
    harness
        .send(person.signed(post(
            &format!("/v1/accounts/handles/{unpaged}/verification"),
            json!(null),
        )))
        .await
        .refused(
            StatusCode::SERVICE_UNAVAILABLE,
            "accounts.handle_unverifiable",
        );
    let page = "https://melee.gg/Profile/Index/SamRivera";
    harness.pages.write(page, "Plays burn.");
    harness
        .send(person.signed(verify()))
        .await
        .refused(StatusCode::CONFLICT, "accounts.handle_proof_missing");
    harness.pages.write(page, &format!("Plays burn. {proof}"));
    let verified = harness
        .send(person.signed(verify()))
        .await
        .expect(StatusCode::OK);
    assert_eq!(verified.body["state"], "verified");
    assert!(verified.body["verified_at"].is_string());

    let listed = |someone: &Person| {
        let call = someone.signed(get("/v1/accounts/handles"));
        async { harness.send(call).await.expect(StatusCode::OK).body }
    };
    assert_eq!(
        listed(&person).await[0]["claim_id"],
        claimed.body["claim_id"]
    );
    assert_eq!(listed(&other).await, json!([]));
    let dropped = format!("/v1/accounts/handles/{claim_id}");
    harness
        .send(other.signed(delete(&dropped)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(delete(&dropped)))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(listed(&person).await[0]["claim_id"], unpaged);
    assert_eq!(listed(&person).await.as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn anyone_reads_the_sources_a_claim_can_be_verified_against_until_the_release_changes() {
    let Some(harness) = Harness::alone("handle_sources").await else {
        return;
    };
    let read = || Person::stranger().anonymous(get("/v1/accounts/handles/sources"));
    harness
        .send(read())
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "accounts.no_release");
    let version = release::version(0);
    let players = release::players(
        &version,
        &[],
        &[
            (
                "topdeck",
                false,
                "https://topdeck.gg/profile/{handle}",
                "TopDeck.gg",
                &["mtg"],
            ),
            ("mtgo", true, "", "Magic Online", &["mtg"]),
            MELEE,
        ],
    )
    .await;
    harness
        .service
        .accounts
        .load_players(&release::bucket(&players), None)
        .await
        .expect("the players release loads");
    let listed = harness.send(read()).await.expect(StatusCode::OK);
    assert_eq!(
        listed.body,
        json!([
            {
                "source": "melee",
                "title": "Melee",
                "games": ["mtg", "fab"],
                "profile_url": "https://melee.gg/Profile/Index/{handle}",
            },
            {
                "source": "topdeck",
                "title": "TopDeck.gg",
                "games": ["mtg"],
                "profile_url": "https://topdeck.gg/profile/{handle}",
            },
        ])
    );
    assert_eq!(listed.headers["cache-control"], "public, max-age=300");
    let tag = format!("\"{version}\"");
    assert_eq!(listed.headers["etag"], tag.as_str());
    harness
        .send(read().header("if-none-match", &tag))
        .await
        .expect(StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn a_token_or_an_app_that_ended_more_than_a_year_ago_is_swept() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let mut tokens = Vec::new();
    for name in ["Revoked long ago", "Expired long ago", "Revoked today"] {
        let made = harness
            .send(person.signed(post(
                "/v1/accounts/tokens",
                json!({ "name": name, "scopes": ["social:read"] }),
            )))
            .await
            .expect(StatusCode::CREATED);
        tokens.push(made.body["token_id"].as_str().unwrap().to_owned());
    }
    for token in [&tokens[0], &tokens[2]] {
        harness
            .send(person.signed(delete(&format!("/v1/accounts/tokens/{token}"))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    granted(&harness, &person, "lists:read").await;
    let grants = harness
        .send(person.signed(get("/v1/accounts/grants")))
        .await
        .expect(StatusCode::OK);
    let grant = grants.body[0]["grant_id"].as_str().unwrap().to_owned();
    harness
        .send(person.signed(delete(&format!("/v1/accounts/grants/{grant}"))))
        .await
        .expect(StatusCode::NO_CONTENT);

    let mut admin = harness.database.admin().await;
    for (statement, id) in [
        (
            "UPDATE accounts.tokens SET revoked_at = now() - interval '366 days' WHERE token_id = $1::uuid",
            &tokens[0],
        ),
        (
            "UPDATE accounts.tokens SET expires_at = now() - interval '366 days' WHERE token_id = $1::uuid",
            &tokens[1],
        ),
        (
            "UPDATE accounts.grants SET revoked_at = now() - interval '366 days' WHERE grant_id = $1::uuid",
            &grant,
        ),
    ] {
        sqlx::query(statement)
            .bind(id)
            .execute(&mut admin)
            .await
            .expect("an end can be set back by the database's owner");
    }
    harness.service.accounts.sweep().await.unwrap();

    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT token_id::text FROM accounts.tokens WHERE user_id = $1 ORDER BY created_at",
    )
    .bind(person.user.0)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert_eq!(
        kept,
        [tokens[2].clone()],
        "only a token that ended within the year stays"
    );
    let grants: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts.grants WHERE user_id = $1")
        .bind(person.user.0)
        .fetch_one(&mut admin)
        .await
        .unwrap();
    assert_eq!(grants, 0, "a grant revoked more than a year ago is gone");
}
