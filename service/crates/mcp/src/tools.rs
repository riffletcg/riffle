//! The tools: each is one of the API's operations, with its input and output schemas taken
//! from the API's own description, so a tool changes only when its route does.

use axum::body::Body;
use axum::http::{Method, Request, header};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Map, Value, json};
use url::form_urlencoded;

/// Every tool, by its name, with the id of the operation it calls. The release's terms, the
/// catalog, prices, the metagame, and what people have made public need no grant; a user's
/// collection, notices, trades, ranks, profile, and groups need their grant, and each only
/// the scope its area asks of any token.
pub const TOOLS: &[(&str, &str)] = &[
    ("read_release", "catalog_read_release"),
    ("list_games", "catalog_list_games"),
    ("list_sets", "catalog_list_sets"),
    ("search_items", "search_search_items"),
    ("read_item", "catalog_read_item"),
    ("list_printings", "catalog_list_printings"),
    ("read_prices", "market_read_prices"),
    ("read_price_history", "market_read_history"),
    ("read_price_histories", "market_read_histories"),
    ("list_events", "metagame_list_events"),
    ("read_event", "metagame_read_event"),
    ("read_event_list", "metagame_read_list"),
    ("list_public_lists", "lists_list_public"),
    ("search_public", "search_search_public"),
    ("list_holdings", "collection_list_holdings"),
    ("match_import", "collection_match_rows"),
    ("list_notices", "notifications_list_notices"),
    ("list_trades", "trading_list_trades"),
    ("read_ranks", "play_latest"),
    ("read_profile", "social_read_own"),
    ("list_groups", "social_list_groups"),
];

/// What a part of a path keeps encoded: everything but the unreserved characters (RFC 3986,
/// section 2.3).
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The argument a tool's request body is given as.
const BODY: &str = "body";

/// One tool: the route it calls, the arguments that fill the route's path, query, and body,
/// and the definition `tools/list` gives.
#[derive(Debug)]
pub(crate) struct Tool {
    method: Method,
    path: String,
    in_path: Vec<String>,
    in_query: Vec<String>,
    takes_body: bool,
    required: Vec<String>,
    pub(crate) definition: Value,
}

/// Every tool, in the order they are listed.
#[derive(Debug)]
pub(crate) struct Tools(Vec<(&'static str, Tool)>);

impl Tools {
    /// The tools of [`TOOLS`], read from the API's description, or which one names an
    /// operation the description does not have.
    pub(crate) fn from_description(description: &Value) -> Result<Self, String> {
        let components = &description["components"];
        let mut tools = Vec::new();
        for (name, id) in TOOLS {
            let (method, path, operation) = find(description, id).ok_or_else(|| {
                format!("the tool {name} calls {id}, which the API does not have")
            })?;
            tools.push((*name, Tool::new(name, method, path, operation, components)?));
        }
        Ok(Self(tools))
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Tool> {
        self.0
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, tool)| tool)
    }

    /// The result of `tools/list`: every tool, on one page.
    pub(crate) fn list(&self) -> Value {
        let tools: Vec<&Value> = self.0.iter().map(|(_, tool)| &tool.definition).collect();
        json!({ "tools": tools })
    }
}

/// The method, path, and description of the operation of an id.
fn find<'a>(description: &'a Value, id: &str) -> Option<(Method, &'a str, &'a Value)> {
    let paths = description["paths"].as_object()?;
    paths.iter().find_map(|(path, item)| {
        let methods = item.as_object()?;
        methods.iter().find_map(|(method, operation)| {
            (operation["operationId"] == id)
                .then(|| {
                    Some((
                        method.to_uppercase().parse().ok()?,
                        path.as_str(),
                        operation,
                    ))
                })
                .flatten()
        })
    })
}

impl Tool {
    fn new(
        name: &str,
        method: Method,
        path: &str,
        operation: &Value,
        components: &Value,
    ) -> Result<Self, String> {
        let mut defs = Map::new();
        let mut properties = Map::new();
        let (mut in_path, mut in_query, mut required) = (Vec::new(), Vec::new(), Vec::new());
        for parameter in operation["parameters"].as_array().into_iter().flatten() {
            let parameter = resolve(parameter, components);
            let place = parameter["in"].as_str().unwrap_or_default();
            if let (Some(field), "path" | "query") = (parameter["name"].as_str(), place) {
                let mut schema = localise(&parameter["schema"], components, &mut defs);
                if let (Some(schema), Some(said)) =
                    (schema.as_object_mut(), parameter["description"].as_str())
                {
                    schema.insert("description".to_owned(), json!(said));
                }
                properties.insert(field.to_owned(), schema);
                if place == "path" || parameter["required"] == true {
                    required.push(field.to_owned());
                }
                if place == "path" {
                    in_path.push(field.to_owned());
                } else {
                    in_query.push(field.to_owned());
                }
            }
        }
        let body = operation
            .get("requestBody")
            .map(|body| resolve(body, components));
        if let Some(body) = body {
            let schema = &body["content"]["application/json"]["schema"];
            let mut schema = localise(schema, components, &mut defs);
            if let Some(schema) = schema.as_object_mut() {
                schema.insert("description".to_owned(), json!("The request's body."));
            }
            properties.insert(BODY.to_owned(), schema);
            if body["required"] == true {
                required.push(BODY.to_owned());
            }
        }
        let mut input = json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        });
        if !defs.is_empty() {
            input["$defs"] = Value::Object(defs);
        }

        let summary = operation["summary"].as_str().unwrap_or(name);
        let mut description = summary.to_owned();
        if let Some(more) = operation["description"]
            .as_str()
            .filter(|more| *more != summary)
        {
            description.push_str("\n\n");
            description.push_str(more);
        }
        description.push_str(if open(operation) {
            "\n\nAnyone may call this; it needs no grant."
        } else {
            "\n\nThis reads or changes the user's own data, so it needs the grant they gave."
        });
        let mut definition = json!({
            "name": name,
            "title": summary,
            "description": description,
            "inputSchema": input,
            "annotations": {
                "readOnlyHint": method == Method::GET,
                "openWorldHint": false,
            },
        });
        if let Some(output) = output(operation, components) {
            definition["outputSchema"] = output;
        }
        Ok(Self {
            method,
            path: path.to_owned(),
            in_path,
            in_query,
            takes_body: body.is_some(),
            required,
            definition,
        })
    }

    /// The request to the tool's route that a call with these arguments makes, or why the
    /// arguments cannot make one.
    pub(crate) fn request(&self, arguments: &Map<String, Value>) -> Result<Request<Body>, String> {
        if let Some(unknown) = arguments.keys().find(|name| !self.takes(name)) {
            return Err(format!("The tool takes no argument {unknown}."));
        }
        if let Some(missing) = self
            .required
            .iter()
            .find(|name| arguments.get(*name).is_none_or(Value::is_null))
        {
            return Err(format!("The argument {missing} is required."));
        }
        let mut path = self.path.clone();
        for name in &self.in_path {
            let value = scalar(name, &arguments[name])?;
            let encoded = utf8_percent_encode(&value, SEGMENT).to_string();
            path = path.replace(&format!("{{{name}}}"), &encoded);
        }
        let mut query = form_urlencoded::Serializer::new(String::new());
        for name in &self.in_query {
            match arguments.get(name) {
                None | Some(Value::Null) => {}
                Some(Value::Array(values)) => {
                    for value in values {
                        query.append_pair(name, &scalar(name, value)?);
                    }
                }
                Some(value) => {
                    query.append_pair(name, &scalar(name, value)?);
                }
            }
        }
        let query = query.finish();
        if !query.is_empty() {
            path = format!("{path}?{query}");
        }
        let request = Request::builder()
            .method(self.method.clone())
            .uri(path)
            .header(header::ACCEPT, "application/json");
        let made = match arguments.get(BODY).filter(|_| self.takes_body) {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        made.map_err(|_| "The arguments do not make a request the API takes.".to_owned())
    }

    fn takes(&self, name: &str) -> bool {
        self.in_path
            .iter()
            .chain(&self.in_query)
            .any(|known| known == name)
            || (self.takes_body && name == BODY)
    }
}

/// An argument that fills one part of a path or a query.
fn scalar(name: &str, value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        Value::Bool(yes) => Ok(yes.to_string()),
        _ => Err(format!(
            "The argument {name} is a string, a number, or true or false."
        )),
    }
}

/// Whether anyone may call an operation: its security names no requirement as one choice.
fn open(operation: &Value) -> bool {
    operation["security"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|requirement| requirement.as_object().is_some_and(Map::is_empty))
}

/// The schema of an operation's answer, when the answer is an object, which is what a
/// tool's structured result must be.
fn output(operation: &Value, components: &Value) -> Option<Value> {
    let responses = &operation["responses"];
    let answered = ["200", "201"]
        .iter()
        .find_map(|status| responses.get(*status))?;
    let schema = &resolve(answered, components)["content"]["application/json"]["schema"];
    let root = resolve(schema, components);
    if root["type"] != "object" {
        return None;
    }
    let mut defs = Map::new();
    let mut output = localise(root, components, &mut defs);
    if !defs.is_empty() {
        output["$defs"] = Value::Object(defs);
    }
    Some(output)
}

/// What a reference to the description's components refers to, followed as far as it goes.
fn resolve<'a>(value: &'a Value, components: &'a Value) -> &'a Value {
    let mut value = value;
    while let Some(target) = value["$ref"]
        .as_str()
        .and_then(|reference| reference.strip_prefix("#/components/"))
        .and_then(|rest| rest.split_once('/'))
        .map(|(kind, name)| &components[kind][name])
    {
        value = target;
    }
    value
}

/// A copy of a schema that stands on its own: each schema of the components it refers to is
/// copied into `defs`, and referred to there.
fn localise(value: &Value, components: &Value, defs: &mut Map<String, Value>) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, inner)| {
                    let named = inner
                        .as_str()
                        .and_then(|reference| reference.strip_prefix("#/components/schemas/"))
                        .filter(|_| key == "$ref");
                    let copied = match named {
                        Some(name) => {
                            if !defs.contains_key(name) {
                                // Held first, so a schema that refers to itself ends here.
                                defs.insert(name.to_owned(), Value::Null);
                                let schema =
                                    localise(&components["schemas"][name], components, defs);
                                defs.insert(name.to_owned(), schema);
                            }
                            json!(format!("#/$defs/{name}"))
                        }
                        None => localise(inner, components, defs),
                    };
                    (key.clone(), copied)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| localise(item, components, defs))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool() -> Tool {
        let description = json!({
            "paths": { "/v1/catalog/games/{game}/items/{item_id}": { "post": {
                "operationId": "catalog_read_item",
                "summary": "One item.",
                "security": [{}, { "bearer": [] }],
                "parameters": [
                    { "name": "game", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "item_id", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "$ref": "#/components/parameters/Page" },
                    { "name": "X-Riffle-Key", "in": "header", "schema": { "type": "string" } }
                ],
                "requestBody": { "required": true, "content": { "application/json": {
                    "schema": { "$ref": "#/components/schemas/Asked" } } } },
                "responses": { "200": { "content": { "application/json": {
                    "schema": { "$ref": "#/components/schemas/Item" } } } } }
            } } },
            "components": {
                "parameters": { "Page": { "name": "page_size", "in": "query", "description": "How many.",
                                          "schema": { "type": "integer" } } },
                "schemas": {
                    "Asked": { "type": "object", "properties": { "names": { "type": "array",
                               "items": { "$ref": "#/components/schemas/Name" } } } },
                    "Name": { "type": "string" },
                    "Item": { "type": "object", "properties": { "name": { "$ref": "#/components/schemas/Name" } } }
                }
            }
        });
        let components = &description["components"];
        let (method, path, operation) = find(&description, "catalog_read_item").unwrap();
        Tool::new("read_item", method, path, operation, components).unwrap()
    }

    #[test]
    fn a_tools_schemas_come_from_its_operation_and_stand_on_their_own() {
        let tool = tool();
        let input = &tool.definition["inputSchema"];
        assert_eq!(input["required"], json!(["game", "item_id", "body"]));
        assert_eq!(input["properties"]["page_size"]["description"], "How many.");
        assert!(input["properties"].get("X-Riffle-Key").is_none());
        assert_eq!(input["properties"]["body"]["$ref"], "#/$defs/Asked");
        assert_eq!(
            input["$defs"]["Asked"]["properties"]["names"]["items"]["$ref"],
            "#/$defs/Name"
        );
        assert_eq!(input["$defs"]["Name"], json!({ "type": "string" }));
        let output = &tool.definition["outputSchema"];
        assert_eq!(output["type"], "object");
        assert_eq!(output["properties"]["name"]["$ref"], "#/$defs/Name");
        assert!(
            tool.definition["description"]
                .as_str()
                .unwrap()
                .contains("no grant")
        );
        assert_eq!(tool.definition["annotations"]["readOnlyHint"], false);
    }

    #[test]
    fn a_call_fills_the_path_and_query_and_refuses_what_the_route_does_not_take() {
        let tool = tool();
        let arguments = json!({ "game": "a b/c", "item_id": "bolt", "page_size": 5, "body": { "names": ["x"] } });
        let request = tool.request(arguments.as_object().unwrap()).unwrap();
        assert_eq!(request.method(), Method::POST);
        assert_eq!(
            request.uri(),
            "/v1/catalog/games/a%20b%2Fc/items/bolt?page_size=5"
        );
        assert_eq!(request.headers()[header::CONTENT_TYPE], "application/json");
        let unknown = json!({ "game": "mtg", "item_id": "bolt", "body": {}, "colour": "red" });
        assert_eq!(
            tool.request(unknown.as_object().unwrap()).unwrap_err(),
            "The tool takes no argument colour."
        );
        let missing = json!({ "body": {} });
        assert_eq!(
            tool.request(missing.as_object().unwrap()).unwrap_err(),
            "The argument game is required."
        );
    }
}
