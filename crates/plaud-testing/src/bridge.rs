use reqwest::{
    blocking::{Client, RequestBuilder},
    header::{HeaderValue, AUTHORIZATION},
    redirect::Policy,
    Url,
};
use serde_json::{json, Value};

use crate::{authorization, endpoint, json_result, parse, TestingError, REQUEST_TIMEOUT};

#[derive(uniffi::Object)]
pub struct Bridge {
    origin: Url,
    authorization: HeaderValue,
    client: Client,
}

#[uniffi::export]
impl Bridge {
    #[uniffi::constructor]
    pub fn new(url: String, token: String) -> Result<Self, TestingError> {
        let mut origin = endpoint(&url)?;
        match (origin.scheme(), origin.path()) {
            ("ws", "/gatt") => {
                origin
                    .set_scheme("http")
                    .expect("ws and http are special schemes");
                origin.set_path("/");
            }
            ("http", "/") => {}
            _ => {
                return Err("expected a ws:// emulator GATT URL or http:// origin"
                    .to_owned()
                    .into())
            }
        }
        let authorization = authorization(&token)?;
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|_| "could not create the emulator HTTP client".to_owned())?;
        Ok(Self {
            origin,
            authorization,
            client,
        })
    }

    pub fn command(&self, method: String, params: String) -> String {
        json_result(parse(&params).and_then(|params| {
            let body = self
                .client
                .post(self.url("/api/command"))
                .json(&json!({ "method": method, "params": params }));
            let mut response = self.call(body)?;
            response
                .as_object_mut()
                .and_then(|object| object.remove("result"))
                .ok_or_else(|| "the emulator response has no command result".into())
        }))
    }

    pub fn status(&self) -> String {
        json_result(self.call(self.client.get(self.url("/api/status"))))
    }

    pub fn events(&self, since: u64) -> String {
        let mut url = self.url("/api/events");
        url.query_pairs_mut()
            .append_pair("since", &since.to_string());
        json_result(self.call(self.client.get(url)).and_then(|mut response| {
            response
                .as_object_mut()
                .and_then(|object| object.remove("events"))
                .filter(Value::is_array)
                .ok_or_else(|| "the emulator response has no events array".into())
        }))
    }
}

impl Bridge {
    fn url(&self, path: &str) -> Url {
        let mut url = self.origin.clone();
        url.set_path(path);
        url
    }

    fn call(&self, request: RequestBuilder) -> Result<Value, String> {
        let response = request
            .header(AUTHORIZATION, self.authorization.clone())
            .send()
            .map_err(|_| "the emulator HTTP request failed".to_owned())?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!(
                "the emulator HTTP request returned {}",
                status.as_u16()
            ));
        }
        response
            .json()
            .map_err(|_| "the emulator returned invalid JSON".to_owned())
    }
}
