//! The agent-tool server at `/mcp`, against revision 2025-06-18 of the Model Context
//! Protocol: its transport and lifecycle, its tools, and its authorization rules, with the
//! service's own authorization server issuing the grants.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::accounts::{
    APP_LISTENING, agreed, asking, bearer, register_app, send_form, trade, verifier, well_known,
};
use crate::catalog::loaded;
use crate::harness::{Call, Harness, ORIGIN, Person, Reply, get, post};

const VERSION: &str = "2025-06-18";

/// A message to the server, as an agent sends it after the first: saying the revision it
/// speaks and that it takes JSON or an event stream.
fn message(method: &str, params: Value) -> Call {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    post("/mcp", body)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", VERSION)
}

fn tool(name: &str, arguments: Value) -> Call {
    message(
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    )
}

/// A call's result, checked against the tool's output schema when it has one, and the
/// tool's definition.
async fn called(
    harness: &Harness,
    person: &Person,
    token: Option<&str>,
    name: &str,
    arguments: Value,
) -> (Value, Value) {
    let send = |call: Call| match token {
        Some(token) => person.bearing(token, call),
        None => call.header("cf-connecting-ip", "10.200.0.1"),
    };
    let listed = harness
        .send(send(message("tools/list", json!({}))))
        .await
        .expect(StatusCode::OK);
    let tools = listed.body["result"]["tools"]
        .as_array()
        .expect("tools are listed")
        .clone();
    let definition = tools
        .iter()
        .find(|tool| tool["name"] == name)
        .expect("the tool is listed")
        .clone();
    let reply = harness
        .send(send(tool(name, arguments)))
        .await
        .expect(StatusCode::OK);
    let result = reply.body["result"].clone();
    assert_eq!(result["isError"], false, "{result}");
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    if let Some(schema) = definition.get("outputSchema") {
        let validator = jsonschema::validator_for(schema).expect("an output schema is a schema");
        let errors: Vec<String> = validator
            .iter_errors(&result["structuredContent"])
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:#?}");
        assert_eq!(text, result["structuredContent"]);
    }
    (text, definition)
}

/// The challenge of a refusal, which must say where the server describes itself.
fn challenge(reply: &Reply) -> String {
    let challenge = reply.headers["www-authenticate"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        challenge.contains(&format!(
            r#"resource_metadata="{ORIGIN}/.well-known/oauth-protected-resource/mcp""#
        )),
        "{challenge}"
    );
    challenge
}

/// Give an app a grant for the agent tools, asking for the resource in both the
/// authorization request and the token request (RFC 8707), and return its access token.
async fn granted_for_tools(harness: &Harness, person: &Person, scope: &str) -> String {
    let client_id = register_app(harness).await;
    let verifier = verifier();
    let resource = format!("{ORIGIN}/mcp");
    let mut pairs = asking(&client_id, scope, &verifier);
    pairs.push(("resource", resource.clone()));
    let code = agreed(harness, person, &pairs).await;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", APP_LISTENING),
        ("code_verifier", verifier.as_str()),
        ("client_id", client_id.as_str()),
        ("resource", resource.as_str()),
    ];
    let tokens = send_form(harness, "/v1/accounts/oauth/token", &form, None)
        .await
        .expect(StatusCode::OK);
    bearer(&tokens.body).to_owned()
}

#[tokio::test]
async fn an_agent_is_sent_to_the_grant_and_then_reads_its_users_data_as_the_app() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let unasked = harness
        .send(
            Person::stranger()
                .anonymous(tool("list_holdings", json!({})))
                .without("sec-fetch-site"),
        )
        .await
        .expect(StatusCode::UNAUTHORIZED);
    assert!(!challenge(&unasked).contains("error="));

    let resource = well_known(&harness, "/.well-known/oauth-protected-resource/mcp").await;
    assert_eq!(resource["resource"], format!("{ORIGIN}/mcp"));
    assert_eq!(resource["authorization_servers"], json!([ORIGIN]));
    let server = well_known(&harness, "/.well-known/oauth-authorization-server").await;
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));

    let token = granted_for_tools(&harness, &person, "collection:read").await;
    let start = json!({
        "protocolVersion": VERSION,
        "capabilities": {},
        "clientInfo": { "name": "agent", "version": "1" },
    });
    let initialize = post(
        "/mcp",
        json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": start }),
    )
    .header("accept", "application/json, text/event-stream");
    let started = harness
        .send(person.bearing(&token, initialize))
        .await
        .expect(StatusCode::OK);
    assert_eq!(started.body["id"], 0);
    assert_eq!(started.body["result"]["protocolVersion"], VERSION);
    assert_eq!(
        started.body["result"]["capabilities"]["tools"]["listChanged"],
        false
    );
    let initialized = post(
        "/mcp",
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .header("mcp-protocol-version", VERSION);
    harness
        .send(person.bearing(&token, initialized))
        .await
        .expect(StatusCode::ACCEPTED);

    let (holdings, definition) =
        called(&harness, &person, Some(&token), "list_holdings", json!({})).await;
    assert_eq!(holdings["items"], json!([]));
    assert_eq!(definition["annotations"]["readOnlyHint"], true);
    assert!(definition.get("outputSchema").is_some());
    let log = harness
        .send(person.signed(get("/v1/accounts/access-log")))
        .await
        .expect(StatusCode::OK);
    let entry = &log.body["items"][0];
    assert_eq!(entry["actor"], "app");
    assert_eq!(entry["action"], "GET /v1/collection/holdings");
}

#[tokio::test]
async fn a_grant_lacking_the_scope_is_told_which_a_personal_token_is_taken_and_a_session_refused() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let narrow = granted_for_tools(&harness, &person, "lists:read").await;
    let lacking = harness
        .send(person.bearing(&narrow, tool("list_holdings", json!({}))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.scope_required");
    let lacking = challenge(&lacking);
    assert!(
        lacking.contains(r#"error="insufficient_scope""#),
        "{lacking}"
    );
    assert!(lacking.contains(r#"scope="collection:read""#), "{lacking}");

    // A token of the same user's for the API, rather than for the tools, is not passed on.
    let client_id = register_app(&harness).await;
    let verifier = verifier();
    let code = agreed(
        &harness,
        &person,
        &asking(&client_id, "collection:read", &verifier),
    )
    .await;
    let for_api = trade(&harness, &client_id, &code, &verifier)
        .await
        .expect(StatusCode::OK);
    let refused = harness
        .send(person.bearing(bearer(&for_api.body), tool("list_holdings", json!({}))))
        .await
        .expect(StatusCode::UNAUTHORIZED);
    assert!(challenge(&refused).contains(r#"error="invalid_token""#));

    let personal = harness
        .send(person.signed(post(
            "/v1/accounts/tokens",
            json!({ "name": "Agent", "scopes": ["collection:read"] }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let secret = personal.body["secret"].as_str().unwrap();
    let (holdings, _) = called(&harness, &person, Some(secret), "list_holdings", json!({})).await;
    assert_eq!(holdings["items"], json!([]), "a personal token is taken");
    let refused = harness
        .send(person.signed(tool("list_holdings", json!({}))))
        .await
        .refused(StatusCode::UNAUTHORIZED, "mcp.grant_required");
    assert!(challenge(&refused).contains(r#"error="invalid_token""#));
}

#[tokio::test]
async fn the_catalog_tools_need_no_grant_and_the_transport_is_held_to_the_protocol() {
    let Some((harness, _store)) = loaded("mcp", 1).await else {
        return;
    };
    let stranger = Person::stranger();
    let (item, _) = called(
        &harness,
        &stranger,
        None,
        "read_item",
        json!({ "game": "mtg", "item_id": "lightning-bolt" }),
    )
    .await;
    assert_eq!(item["name"], "Lightning Bolt");
    let sent = |call: Call| harness.send(call.header("cf-connecting-ip", "10.200.0.2"));

    let unknown = sent(tool("cast_spell", json!({})))
        .await
        .expect(StatusCode::OK);
    assert_eq!(unknown.body["error"]["code"], -32602);
    let unread = sent(tool("read_item", json!({ "game": "mtg" })))
        .await
        .expect(StatusCode::OK);
    assert_eq!(unread.body["error"]["code"], -32602);
    let missing = sent(tool(
        "read_item",
        json!({ "game": "mtg", "item_id": "no-such-card" }),
    ))
    .await
    .expect(StatusCode::OK);
    assert_eq!(missing.body["result"]["isError"], true);
    assert!(missing.body["result"].get("structuredContent").is_none());
    let unknown_method = sent(message("resources/list", json!({})))
        .await
        .expect(StatusCode::OK);
    assert_eq!(unknown_method.body["error"]["code"], -32601);

    let batch = post(
        "/mcp",
        json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]),
    );
    assert_eq!(
        sent(batch).await.expect(StatusCode::BAD_REQUEST).body["error"]["code"],
        -32600
    );
    let null_id = post(
        "/mcp",
        json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }),
    );
    sent(null_id).await.expect(StatusCode::BAD_REQUEST);
    let older = message("ping", json!({})).header("mcp-protocol-version", "2024-11-05");
    sent(older).await.expect(StatusCode::BAD_REQUEST);
    let stream = sent(get("/mcp").header("accept", "text/event-stream"))
        .await
        .expect(StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(stream.headers["allow"], "POST");
    let from_another_site = message("ping", json!({})).header("origin", "https://elsewhere.test");
    sent(from_another_site)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");
    let answered = sent(message("ping", json!({})))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        answered.body,
        json!({ "jsonrpc": "2.0", "id": 1, "result": {} })
    );
    assert!(answered.headers.contains_key("ratelimit-remaining"));
}
