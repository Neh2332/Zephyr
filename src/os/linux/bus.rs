use std::collections::HashMap;
use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;

use zbus::connection::Builder;
use zbus::OwnedVariant;
use zbus::zvariant::{DynamicType, Type};
use zbus::{Connection, block_on};

pub type Props = HashMap<String, OwnedVariant>;

pub fn session() -> Option<&'static Connection> {
    static MADE: OnceLock<Option<Connection>> = OnceLock::new();
    MADE.get_or_init(|| block_on(Builder::session().method_timeout(Duration::from_secs(4)).build()).ok()).as_ref()
}

pub fn access() -> Option<&'static Connection> {
    static MADE: OnceLock<Option<Connection>> = OnceLock::new();
    MADE.get_or_init(|| {
        let session = session()?;
        let enabled = OwnedVariant::from(true);
        let _ = block_on(session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.freedesktop.DBus.Properties"), "Set", &("org.a11y.Status", "IsEnabled", enabled)));
        let address: String = ask(session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress", &())?;
        block_on(Builder::address(address.as_str()).method_timeout(Duration::from_secs(2)).build()).ok()
    }).as_ref()
}

pub async fn asked<B, R>(bus: &Connection, to: &str, path: &str, of: &str, what: &str, body: &B) -> Option<R>
where
    B: serde::Serialize + DynamicType,
    R: serde::de::DeserializeOwned + Type,
{
    let reply = bus.call_method(Some(to), path, Some(of), what, body).await.ok()?;
    reply.body().deserialize::<R>().ok()
}

pub fn ask<B, R>(bus: &Connection, to: &str, path: &str, of: &str, what: &str, body: &B) -> Option<R>
where
    B: serde::Serialize + DynamicType,
    R: serde::de::DeserializeOwned + Type,
{
    block_on(asked(bus, to, path, of, what, body))
}

pub fn tell<B: serde::Serialize + DynamicType>(bus: &Connection, to: &str, path: &str, of: &str, what: &str, body: &B) -> bool {
    block_on(bus.call_method(Some(to), path, Some(of), what, body)).is_ok()
}

pub fn wait<F: Future>(future: F) -> F::Output {
    access();
    block_on(future)
}

pub fn text(props: &Props, name: &str) -> String {
    props.get(name).and_then(|value| <&str>::try_from(value).ok()).unwrap_or("").to_string()
}
