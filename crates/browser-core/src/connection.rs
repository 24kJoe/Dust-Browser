//! What the web engine found when it checked a page's connection.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Connection {
    /// The engine's own verdict on the whole page, not only on its address.
    pub secure: bool,
    pub certificate: Option<Certificate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct Certificate {
    pub protocol: String,
    pub cipher: String,
    #[serde(rename(deserialize = "subjectName"))]
    pub subject: String,
    pub issuer: String,
    /// Seconds since 1970.
    pub valid_from: f64,
    pub valid_to: f64,
}

impl Connection {
    /// Reads the engine's "visible security state" message. Anything unclear counts as not secure.
    pub fn parse(message: &str) -> Self {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Message {
            visible_security_state: State,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct State {
            security_state: String,
            certificate_security_state: Option<Certificate>,
        }
        match serde_json::from_str::<Message>(message) {
            Ok(Message { visible_security_state: s }) => Self {
                secure: s.security_state == "secure" && s.certificate_security_state.is_some(),
                certificate: s.certificate_security_state,
            },
            Err(_) => Self { secure: false, certificate: None },
        }
    }
}
