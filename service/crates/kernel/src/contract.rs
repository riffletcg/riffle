//! The parts of the service's description that every operation shares: its name, who may
//! call it, the headers every answer may carry, and the parameters every route takes.

use serde_json::Value;
use utoipa::openapi::extensions::ExtensionsBuilder;
use utoipa::openapi::header::HeaderBuilder;
use utoipa::openapi::path::{Operation, Parameter, ParameterBuilder, ParameterIn};
use utoipa::openapi::security::SecurityRequirement;
use utoipa::openapi::{ObjectBuilder, OpenApi, Ref, RefOr, Required, Type};

use crate::edge::{REQUEST_ID, RESERVED_KEY};

/// The security scheme of a browser's session cookie.
pub const SESSION: &str = "session";
/// The security scheme of a bearer token: a device's access token or a personal token.
pub const BEARER: &str = "bearer";

/// Who may call an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Anyone, signed in or not; a session or a token is still recognised and counted.
    Anyone,
    /// Only someone signed in, with a session or a token.
    SignedIn,
    /// Only whoever holds the credential of this security scheme.
    Holder(&'static str),
}

/// Every operation of a description, with its path and method.
pub fn operations(description: &mut OpenApi) -> impl Iterator<Item = (&str, &str, &mut Operation)> {
    description.paths.paths.iter_mut().flat_map(|(path, item)| {
        [
            ("get", &mut item.get),
            ("put", &mut item.put),
            ("post", &mut item.post),
            ("delete", &mut item.delete),
            ("options", &mut item.options),
            ("head", &mut item.head),
            ("patch", &mut item.patch),
            ("trace", &mut item.trace),
        ]
        .into_iter()
        .filter_map(move |(method, operation)| {
            operation
                .as_mut()
                .map(|operation| (path.as_str(), method, operation))
        })
    })
}

/// Name every operation `<area>_<function>`, by its first tag, so that two areas' functions
/// of one name stay apart.
pub fn name_operations(description: &mut OpenApi) {
    for (_, _, operation) in operations(description) {
        let area = operation
            .tags
            .as_ref()
            .and_then(|tags| tags.first())
            .cloned();
        if let (Some(area), Some(function)) = (area, operation.operation_id.as_mut()) {
            *function = format!("{area}_{function}");
        }
    }
}

/// Say on every operation who may call it.
pub fn secure(description: &mut OpenApi, access: impl Fn(&str) -> Access) {
    for (_, _, operation) in operations(description) {
        let id = operation.operation_id.as_deref().unwrap_or_default();
        let schemes = |names: &[&str]| {
            names
                .iter()
                .map(|name| SecurityRequirement::new::<_, _, &str>(*name, []))
                .collect::<Vec<_>>()
        };
        operation.security = Some(match access(id) {
            Access::Anyone => [SecurityRequirement::default()]
                .into_iter()
                .chain(schemes(&[SESSION, BEARER]))
                .collect(),
            Access::SignedIn => schemes(&[SESSION, BEARER]),
            Access::Holder(scheme) => schemes(&[scheme]),
        });
    }
}

/// Keep one parameter in the description's components, and refer every operation that
/// names it to that one. With `everywhere`, every operation takes it.
pub fn share_parameter(description: &mut OpenApi, parameter: Parameter, everywhere: bool) {
    let name = parameter.name.clone();
    let component = name.replace('-', "");
    description
        .components
        .get_or_insert_default()
        .parameters
        .insert(component.clone(), RefOr::T(parameter));
    let shared = RefOr::Ref(Ref::new(format!("#/components/parameters/{component}")));
    for (_, _, operation) in operations(description) {
        let parameters = operation.parameters.get_or_insert_default();
        let before = parameters.len();
        parameters.retain(
            |kept| !matches!(kept, RefOr::T(kept) if kept.name.eq_ignore_ascii_case(&name)),
        );
        if everywhere || parameters.len() < before {
            parameters.push(shared.clone());
        }
    }
}

/// The optional key header the contract reserves for every route (ADR 0037).
pub fn reserved_key() -> Parameter {
    ParameterBuilder::new()
        .name(RESERVED_KEY)
        .parameter_in(ParameterIn::Header)
        .required(Required::False)
        .description(Some(
            "Reserved for a key that raises a client's limits. No client needs one today, and a \
             request with this header is served exactly as one without it.",
        ))
        .schema(Some(ObjectBuilder::new().schema_type(Type::String)))
        .build()
}

/// The headers an answer may carry, each described once: their names, and what they say.
const HEADERS: &[(&str, &str, Type)] = &[
    (
        "X-Request-Id",
        "The request's id, which its log lines carry: the trace id of the `traceparent` sent, \
         or a new one.",
        Type::String,
    ),
    (
        "RateLimit-Limit",
        "How many requests of this kind the caller may make in the current window.",
        Type::Integer,
    ),
    (
        "RateLimit-Remaining",
        "How many of them are left.",
        Type::Integer,
    ),
    (
        "RateLimit-Reset",
        "Seconds until the window ends.",
        Type::Integer,
    ),
    (
        "Retry-After",
        "Seconds to wait before trying again, on a refusal for too many requests or for a \
         request that took too long.",
        Type::Integer,
    ),
    (
        "ETag",
        "The version of what was answered, for a conditional request.",
        Type::String,
    ),
    (
        "X-Riffle-Release",
        "The data release that answered.",
        Type::String,
    ),
    (
        "Deprecation",
        "When what answered was announced as retiring, as `@` and seconds since 1970 (RFC \
         9745). Only an answer from something retiring carries it.",
        Type::String,
    ),
    (
        "Sunset",
        "When what answered stops being served, as an HTTP date (RFC 8594), at least the \
         notice period after its announcement. It comes with `Deprecation`.",
        Type::String,
    ),
];

/// Describe the response headers once, and say on each answer which it may carry: the
/// request's id on every answer, the rate-limit headers on every answer from an area, and
/// `Retry-After` on a refusal. A header an area names on its own answers, such as `ETag`, is
/// referred to the shared one.
pub fn describe_headers(description: &mut OpenApi, limited: impl Fn(&str) -> bool) {
    let components = description.components.get_or_insert_default();
    for (name, meaning, kind) in HEADERS {
        let header = HeaderBuilder::new()
            .schema(Some(ObjectBuilder::new().schema_type(kind.clone())))
            .description(Some(*meaning))
            .build();
        components
            .headers
            .insert((*name).to_owned(), RefOr::T(header));
    }
    let shared = |name: &str| RefOr::Ref(Ref::new(format!("#/components/headers/{name}")));
    for (_, _, operation) in operations(description) {
        let area = operation
            .tags
            .as_ref()
            .and_then(|tags| tags.first())
            .map(String::as_str);
        let counted = area.is_some_and(&limited);
        for (status, response) in &mut operation.responses.responses {
            if let RefOr::T(response) = response {
                for (name, _, _) in HEADERS {
                    let carried = response
                        .headers
                        .keys()
                        .any(|kept| kept.eq_ignore_ascii_case(name));
                    let wanted = name.eq_ignore_ascii_case(REQUEST_ID)
                        || (counted && name.starts_with("RateLimit-"))
                        || (status == "default" && *name == "Retry-After");
                    if carried || wanted {
                        response
                            .headers
                            .retain(|kept, _| !kept.eq_ignore_ascii_case(name));
                        response.headers.insert((*name).to_owned(), shared(name));
                    }
                }
            }
        }
    }
}

/// Write each operation's budget on it, where a client generator and a reader find it: the
/// seconds a request may take, and the most bytes its body may hold.
pub fn describe_budgets(
    description: &mut OpenApi,
    seconds: u64,
    body_most: impl Fn(&str) -> usize,
) {
    for (path, _, operation) in operations(description) {
        let mut budget = serde_json::Map::new();
        budget.insert("seconds".to_owned(), Value::from(seconds));
        if operation.request_body.is_some() {
            budget.insert("body_bytes_most".to_owned(), Value::from(body_most(path)));
        }
        let extensions = ExtensionsBuilder::new()
            .add("x-riffle-budget", Value::Object(budget))
            .build();
        operation
            .extensions
            .get_or_insert_default()
            .merge(extensions);
    }
}
