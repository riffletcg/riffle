//! The accounts area: signing in, sessions, tokens, consents, keys, export, erasure, and
//! what staff may do, each through its routes and each refusal through its code.

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use object_store::ObjectStoreExt;
use object_store::path::Path;
use riffle_service_accounts::{LINK_COOKIE, SESSION_COOKIE};
use serde_json::{Value, json};
use webauthn_authenticator_rs::prelude::{
    CreationChallengeResponse, PublicKeyCredential, RequestChallengeResponse, Url,
    WebauthnAuthenticator,
};
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

use crate::harness::{Harness, ORIGIN, Person, Reply, delete, get, post, post_bytes, put};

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
async fn a_refresh_token_is_traded_once_and_the_old_pair_stops_working() {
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
    harness
        .send(device.anonymous(refresh(&first.body["refresh_token"])))
        .await
        .refused(StatusCode::UNAUTHORIZED, "accounts.refresh_refused");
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
    harness
        .send(plain.signed(post(&format!("{path}/close"), json!(null))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    harness
        .send(staff.signed(post(&format!("{path}/close"), json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(subject.signed(get("/v1/accounts/me")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    let closed = harness
        .send(staff.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert!(closed.body["deleted_at"].is_string());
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
