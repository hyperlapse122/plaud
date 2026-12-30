use std::cell::RefCell;
use std::collections::VecDeque;

use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use serde_json::{json, Value};

use super::*;

// Synthetic Fernet fixtures generated offline with OpenSSL and Python.
const RESPONSE_KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const KEYS: &str = include_str!("../fixtures/keys.json");
const SIGNATURE: &str = include_str!("../fixtures/signature.txt");
const SIGN_IN: &str = r#"{"status":0,"uid":"test-account","access_token":"test-token"}"#;
const REGION: &str = "https://api-test.plaud.ai";

struct Server {
    requests: RefCell<Vec<Request<Vec<u8>>>>,
    replies: RefCell<VecDeque<(u16, String)>>,
}

impl Server {
    fn new(replies: impl IntoIterator<Item = (u16, String)>) -> Self {
        Self {
            requests: RefCell::new(Vec::new()),
            replies: RefCell::new(replies.into_iter().collect()),
        }
    }

    fn ok(replies: &[&str]) -> Self {
        Self::new(replies.iter().map(|reply| (200, (*reply).to_owned())))
    }

    fn send(&self, request: Request<&[u8]>) -> Result<(u16, String), Error> {
        self.requests.borrow_mut().push(request.map(<[u8]>::to_vec));
        Ok(self
            .replies
            .borrow_mut()
            .pop_front()
            .expect("fixture reply"))
    }
}

#[test]
fn sign_in_and_reload_for_device_operations() {
    let region = json!({"status": -302, "data": {"domains": {"api": REGION}}});
    let server = Server::ok(&[
        &region.to_string(),
        SIGN_IN,
        KEYS,
        SIGNATURE,
        r#"{"status":0,"data":{"is_bind":false}}"#,
        r#"{"status":0}"#,
        r#"{"status":0,"data":{"is_bind":true}}"#,
        r#"{"status":0,"data_version":{"version_code":"V67585","version_number":67585,"download_url":"https://example.invalid/unused.bin","bin_md5":"unused"}}"#,
        r#"{"status":0,"data":{"version_code":"V67586","version_number":"67586"}}"#,
    ]);
    let send = |request: Request<&[u8]>| server.send(request);
    let account =
        Account::sign_in_with("a+b@example.test", "p&ss wörd", RESPONSE_KEY, &send).unwrap();
    assert_eq!(account.account_id, "test-account");
    let public = rsa::PublicKey::from_public_key_der(&account.public_key_der).unwrap();
    let private = rsa::PrivateKey::from_pkcs8_der(&account.private_key_der).unwrap();
    assert_eq!(public, rsa::PublicKey::from(&private));

    let stored = serde_json::to_string(&account).unwrap();
    assert!(!stored.contains("wörd"));
    let restored: Account = serde_json::from_str(&stored).unwrap();
    assert_eq!(restored.account_id, account.account_id);
    assert_eq!(restored.public_key_der, account.public_key_der);
    assert_eq!(restored.private_key_der, account.private_key_der);

    let client = restored.session.client(&send).unwrap();
    assert_eq!(client.sign_serial("test-serial").unwrap(), vec![255, 238]);
    // The first check returns unbound. A second check reports an existing binding.
    for _ in 0..2 {
        client
            .register_note_pro_if_needed("8810000000000001", 67585)
            .unwrap();
    }
    assert_eq!(
        client.firmware_version("881/region", "V 67328&").unwrap(),
        ("V67585".into(), 67585)
    );
    assert_eq!(
        client.firmware_version("881", "V67585").unwrap(),
        ("V67586".into(), 67586)
    );

    let calls = server.requests.borrow();
    assert_eq!(calls[0].uri().host(), Some("api.plaud.ai"));
    assert_eq!(
        calls[0].headers()[header::CONTENT_TYPE],
        "application/x-www-form-urlencoded"
    );
    for request in &calls[..2] {
        assert_eq!(request.method(), Method::POST);
        assert_eq!(request.uri().path(), "/user-app/no-auth/auth/access-token");
        assert!(!request.headers().contains_key(header::AUTHORIZATION));
        let body = url::form_urlencoded::parse(request.body()).collect::<Vec<_>>();
        assert_eq!(
            body,
            vec![
                ("username".into(), "a+b@example.test".into()),
                ("password".into(), "p&ss wörd".into()),
                ("client_id".into(), "android".into()),
            ]
        );
    }
    for request in &calls[1..] {
        assert_eq!(request.uri().host(), Some("api-test.plaud.ai"));
    }
    for request in &calls[2..] {
        assert_eq!(
            request.headers()[header::AUTHORIZATION],
            "Bearer test-token"
        );
    }
    assert_eq!(calls[2].uri().path(), "/device-app/e2ee/gen_key");
    assert!(calls[2].body().is_empty());
    for request in &calls[2..4] {
        assert_eq!(request.headers()["x-encrypt-response"], "1");
    }
    assert_eq!(calls[3].uri().path(), "/device-app/device/sn-sign");
    assert_eq!(
        serde_json::from_slice::<Value>(calls[3].body()).unwrap(),
        json!({"sns":["test-serial"]})
    );
    assert_eq!(calls[4].uri().path(), "/device-app/device/check-sn-info");
    assert_eq!(
        serde_json::from_slice::<Value>(calls[4].body()).unwrap(),
        json!({"sn":"8810000000000001","model":"881"})
    );
    assert_eq!(calls[5].uri().path(), "/device-app/device/bind");
    assert_eq!(
        serde_json::from_slice::<Value>(calls[5].body()).unwrap(),
        json!({
            "sn":"8810000000000001", "name":"Plaud Note Pro", "model":"881", "version_number":"67585",
        })
    );
    assert_eq!(calls[6].uri().path(), "/device-app/device/check-sn-info");
    assert_eq!(calls[7].method(), Method::GET);
    assert_eq!(
        calls[7].uri().path(),
        "/device-app/device/version/881%2Fregion"
    );
    assert_eq!(calls[7].uri().query(), Some("version_code=V+67328%26"));
    assert_eq!(calls[7].headers()["app-versionnumber"], "4.8.0");
}

#[test]
fn password_stays_with_validated_https_origins() {
    for origin in [
        "http://api.plaud.ai",
        "https://notplaud.ai",
        "https://api.plaud.ai.example.test",
        "https://api.plaud.ai:8443",
        "https://user@api.plaud.ai",
        "https://api.plaud.ai/sibling",
        "https://api.plaud.ai?query",
        "https://api.plaud.ai#fragment",
        "https://127.0.0.1",
    ] {
        let reply = json!({"status": -302, "data": {"domains": {"api": origin}}});
        let server = Server::ok(&[&reply.to_string()]);
        let result = Account::sign_in_with("a", "b", RESPONSE_KEY, &|req| server.send(req));
        assert!(matches!(result, Err(Error::InvalidApiOrigin)), "{origin}");
        assert_eq!(server.requests.borrow().len(), 1);
    }

    let region = json!({"status": -302, "data": {"domains": {"api": REGION}}}).to_string();
    let server = Server::ok(&[&region, &region]);
    let result = Account::sign_in_with("a", "b", RESPONSE_KEY, &|req| server.send(req));
    assert!(matches!(result, Err(Error::RepeatedRegionalRedirect)));

    let server = Server::new([(307, String::new())]);
    let result = Account::sign_in_with("a", "b", RESPONSE_KEY, &|req| server.send(req));
    assert!(matches!(result, Err(Error::Http { status: 307 })));
    assert_eq!(server.requests.borrow().len(), 1);
}

#[test]
fn rejects_invalid_response_keys_and_preserves_refusal_status() {
    let server = Server::ok(&[]);
    let result = Account::sign_in_with("a", "b", "", &|req| server.send(req));
    assert!(matches!(result, Err(Error::InvalidResponseKey)));
    assert!(server.requests.borrow().is_empty());

    let wrong_key = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    let server = Server::ok(&[SIGN_IN, KEYS]);
    let result = Account::sign_in_with("a", "b", wrong_key, &|req| server.send(req));
    assert!(matches!(result, Err(Error::EncryptedReply)));

    let server = Server::ok(&[r#"{"status":-1,"msg":"refused"}"#]);
    let result = Account::sign_in_with("a", "b", RESPONSE_KEY, &|req| server.send(req));
    assert!(matches!(result, Err(Error::Refused { status: -1 })));

    let server = Server::new([(401, String::new())]);
    let result = Account::sign_in_with("a", "b", RESPONSE_KEY, &|req| server.send(req));
    assert!(matches!(result, Err(Error::Http { status: 401 })));
}

#[test]
fn restored_api_origin_is_checked_before_sending_the_token() {
    let stored = json!({
        "account_id": "test",
        "public_key_der": [],
        "private_key_der": [],
        "session": {
            "api_origin": "https://example.test",
            "access_token": "fixture",
            "response_key": RESPONSE_KEY,
        }
    });
    let restored: Account = serde_json::from_value(stored).unwrap();
    assert!(matches!(
        restored.is_registered("test-serial", "881"),
        Err(Error::InvalidApiOrigin)
    ));
}

#[test]
fn registration_refusal_is_not_an_unbound_recorder() {
    let server = Server::ok(&[SIGN_IN, KEYS, r#"{"status":1,"msg":"refused"}"#]);
    let send = |request: Request<&[u8]>| server.send(request);
    let account = Account::sign_in_with("a", "b", RESPONSE_KEY, &send).unwrap();
    let client = account.session.client(&send).unwrap();
    assert!(matches!(
        client.register_note_pro_if_needed("8810000000000001", 67585),
        Err(Error::Refused { status: 1 })
    ));
    assert_eq!(server.requests.borrow().len(), 3);
}
