//! SignalR JSON over negotiated long polling. The only request destination is
//! the official referee hub. Transport IDs, raw completions and errors stay here.
use super::{Error, OsuApi, Token};
use reqwest::{Method, blocking::RequestBuilder};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const HUB: &str = "https://spectator.osu.ppy.sh/referee";
const LIMIT: u64 = 512 * 1024;
const SEPARATOR: u8 = 0x1e;

pub(super) struct Hub {
    api: OsuApi,
    token: Token,
    origin: String,
    connection: Zeroizing<String>,
    sequence: u64,
}

impl Hub {
    pub(super) fn open(api: OsuApi, token: Token) -> Result<Self, Error> {
        #[cfg(any(test, feature = "test-helpers"))]
        let origin = format!("{}/referee", api.0.origin);
        #[cfg(any(test, feature = "test-helpers"))]
        let endpoint = if api.0.origin.starts_with("http://127.0.0.1:") {
            origin.as_str()
        } else {
            HUB
        };
        #[cfg(not(any(test, feature = "test-helpers")))]
        let endpoint = HUB;
        let mut hub = Self {
            api,
            token,
            origin: endpoint.into(),
            connection: Zeroizing::default(),
            sequence: 0,
        };
        let negotiate = hub
            .token
            .client
            .post(format!("{endpoint}/negotiate?negotiateVersion=1"));
        let reply: Value =
            serde_json::from_slice(&hub.send(negotiate, false)?).map_err(|_| Error::Response)?;
        let id = reply["connectionToken"]
            .as_str()
            .filter(|id| {
                (1..=512).contains(&id.len())
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            })
            .ok_or(Error::Response)?;
        if !reply["availableTransports"]
            .as_array()
            .is_some_and(|options| {
                options.iter().any(|transport| {
                    transport["transport"] == "LongPolling"
                        && transport["transferFormats"]
                            .as_array()
                            .is_some_and(|formats| formats.iter().any(|format| format == "Text"))
                })
            })
        {
            return Err(Error::Response);
        }
        hub.connection.push_str(id);
        if !hub.request(Method::GET, None)?.is_empty() {
            return Err(Error::Response);
        }
        hub.post(json!({"protocol":"json", "version":1}))?;
        let handshake = hub.request(Method::GET, None)?;
        if !handshake.ends_with(&[SEPARATOR])
            || !serde_json::from_slice::<Value>(&handshake[..handshake.len() - 1])
                .is_ok_and(|value| value == json!({}))
        {
            return Err(Error::Response);
        }
        Ok(hub)
    }

    fn check(&self) -> Result<(), Error> {
        let key = self
            .api
            .0
            .vault
            .load()?
            .filter(|key| key.enabled)
            .ok_or(Error::Disconnected)?;
        if self.api.session()?.suspended || !self.token.matches(&key) {
            return Err(Error::Changed);
        }
        if let Some(wait) = self.api.retry_after() {
            return Err(Error::RateLimited(wait));
        }
        Ok(())
    }

    fn send(&self, request: RequestBuilder, closing: bool) -> Result<Vec<u8>, Error> {
        self.check()?;
        let response = request
            .timeout(Duration::from_secs(9))
            .bearer_auth(self.token.value.as_str())
            .send()
            .map_err(|_| Error::Network)?;
        self.api.observe(&response)?;
        match response.status().as_u16() {
            204 if closing => return Ok(Vec::new()),
            200 | 202 => {}
            401 | 403 => return Err(Error::RefereeAccess),
            429 => return Err(Error::RateLimited(self.api.retry_after().unwrap_or(60))),
            _ => return Err(Error::Network),
        }
        crate::http::read_limited(response, LIMIT)
    }

    fn request(&self, method: Method, body: Option<String>) -> Result<Vec<u8>, Error> {
        let closing = method == Method::DELETE;
        let mut request = self
            .token
            .client
            .request(method, &self.origin)
            .query(&[("id", self.connection.as_str())]);
        if let Some(body) = body {
            request = request
                .header("Content-Type", "text/plain;charset=UTF-8")
                .body(body);
        }
        self.send(request, closing)
    }

    fn post(&self, message: Value) -> Result<(), Error> {
        self.request(Method::POST, Some(format!("{message}\x1e")))?;
        Ok(())
    }

    // Exactly one RPC at a time. Long polling returns earlier events and its
    // matching completion, sometimes together. Never replay a write on timeout.
    pub(super) fn invoke(
        &mut self,
        target: &str,
        arguments: Value,
        mut event: impl FnMut(&str, &Value) -> Result<(), Error>,
    ) -> Result<Value, Error> {
        self.sequence += 1;
        let id = self.sequence.to_string();
        self.post(json!({"type":1,"invocationId":id,"target":target,"arguments":arguments}))?;
        let until = Instant::now() + Duration::from_secs(12);
        for _ in 0..12 {
            if Instant::now() > until {
                break;
            }
            let body = self.request(Method::GET, None)?;
            if !body.ends_with(&[SEPARATOR]) {
                return Err(Error::Response);
            }
            let mut completion = None;
            for (index, record) in body[..body.len() - 1]
                .split(|b| *b == SEPARATOR)
                .enumerate()
            {
                if index >= 512 {
                    return Err(Error::Response);
                }
                let mut frame: Value =
                    serde_json::from_slice(record).map_err(|_| Error::Response)?;
                match frame["type"].as_u64() {
                    Some(1) => {
                        let target = frame["target"].as_str().ok_or(Error::Response)?;
                        let args = frame["arguments"].as_array().ok_or(Error::Response)?;
                        if let [info] = args.as_slice() {
                            event(target, info)?;
                        } else {
                            return Err(Error::Response);
                        }
                    }
                    Some(3) if frame["invocationId"] == id && completion.is_none() => {
                        // A denied command leaves this session usable. Drain the
                        // remaining events in this poll before reporting the error.
                        completion = Some(if frame.get("error").is_some() {
                            Err(if matches!(target, "JoinRoom" | "ListRooms") {
                                Error::RefereeAccess
                            } else {
                                Error::RefereeAction
                            })
                        } else {
                            Ok(frame["result"].take())
                        });
                    }
                    Some(6) => {}
                    Some(7) => return Err(Error::Network),
                    _ => return Err(Error::Response),
                }
            }
            if let Some(reply) = completion {
                self.check()?;
                return reply;
            }
        }
        Err(Error::Network)
    }

    pub(super) fn close(self) -> Result<(), Error> {
        self.request(Method::DELETE, None)?;
        Ok(())
    }
}
