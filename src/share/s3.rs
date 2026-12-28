//! Blobs as objects under `nightbook/<vault>/` in a bucket that speaks S3.

use super::{LARGEST, Route, trouble};
use crate::record::Id;
use anyhow::{Context, Result};
use rusty_s3::actions::ListObjectsV2;
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// This, the region and the bucket are in the pairing code, and then need not be given.
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub bucket: String,
    pub key: String,
    pub secret: String,
    /// The bucket is part of the server's name, not of the path. Found out when the route is added.
    #[serde(default)]
    pub virtual_host: bool,
}

pub struct S3 {
    bucket: Bucket,
    credentials: Credentials,
    prefix: String,
    agent: ureq::Agent,
}

const SIGNED_FOR: Duration = Duration::from_secs(600);

impl S3 {
    pub fn open(key: &Key, vault: &Id) -> Result<S3> {
        let bad = |_| trouble("This is not the address of a storage server.", "It looks like https://s3.example.com.");
        let endpoint = key.endpoint.trim().trim_end_matches('/');
        let endpoint = if endpoint.contains("://") { endpoint.to_owned() } else { format!("https://{endpoint}") };
        let style = if key.virtual_host { UrlStyle::VirtualHost } else { UrlStyle::Path };
        let region = if key.region.is_empty() { "auto".to_owned() } else { key.region.clone() };
        let bucket = Bucket::new(endpoint.parse().map_err(|_| bad(()))?, style, key.bucket.clone(), region);
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_global(Some(Duration::from_secs(600)))
            .build();
        Ok(S3 {
            bucket: bucket.map_err(|_| bad(()))?,
            credentials: Credentials::new(key.key.trim(), key.secret.trim()),
            prefix: format!("nightbook/{vault}/"),
            agent: agent.into(),
        })
    }

    /// The vaults in this bucket, whichever one this was opened for.
    pub fn vaults(&self) -> Result<Vec<Id>> {
        let folders =
            self.pages("nightbook/", "/", |page| page.common_prefixes.into_iter().map(|p| p.prefix).collect())?;
        Ok(folders.iter().filter_map(|folder| Id::parse(folder.split('/').nth(1)?)).collect())
    }

    fn pages(
        &self,
        prefix: &str,
        delimiter: &str,
        read: impl Fn(rusty_s3::actions::ListObjectsV2Response) -> Vec<String>,
    ) -> Result<Vec<String>> {
        let (mut names, mut next) = (Vec::new(), None::<String>);
        // Far more than we ever write, for a server that never ends its list.
        while names.len() < 100_000 {
            let mut action = self.bucket.list_objects_v2(Some(&self.credentials));
            action.with_prefix(prefix);
            if !delimiter.is_empty() {
                action.with_delimiter(delimiter);
            }
            if let Some(token) = next.take() {
                action.with_continuation_token(token);
            }
            let page = self.finish(self.agent.get(action.sign(SIGNED_FOR).as_str()).call(), "list")?;
            let mut page =
                ListObjectsV2::parse_response(std::str::from_utf8(&page)?).context("not a list of objects")?;
            next = page.next_continuation_token.take();
            let found = read(page);
            if next.is_none() || found.is_empty() {
                names.extend(found);
                break;
            }
            names.extend(found);
        }
        Ok(names)
    }

    fn finish(&self, answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>, doing: &str) -> Result<Vec<u8>> {
        let mut answer = answer.map_err(|e| {
            trouble(format!("The storage server cannot be reached ({e})."), "Check its address and the connection.")
        })?;
        let body = answer.body_mut().with_config().limit(LARGEST).read_to_vec()?;
        if answer.status().is_success() {
            return Ok(body);
        }
        let said = String::from_utf8_lossy(&body[..body.len().min(4096)]).into_owned();
        let tag = |name: &str| said.split_once(&format!("<{name}>"))?.1.split_once('<').map(|(text, _)| text.trim());
        Err(self.explain(tag("Code").unwrap_or_default(), answer.status().as_u16(), tag("Message"), doing))
    }

    fn explain(&self, code: &str, status: u16, message: Option<&str>, doing: &str) -> anyhow::Error {
        let bucket = self.bucket.name();
        match (code, status) {
            ("InvalidAccessKeyId" | "SignatureDoesNotMatch" | "Unauthorized", _) | (_, 401) => {
                trouble("The storage server does not know this key.", "Copy the key and its secret again.")
            }
            ("NoSuchBucket", _) => trouble(format!("There is no bucket named {bucket}."), "Check its name."),
            ("NoSuchKey", _) => trouble("The storage server lost a file.", "Nothing: the next round repairs it."),
            ("AccessDenied", _) | ("", 403) => trouble(
                format!("This key may not {doing} files in {bucket}."),
                "Give it the right to list, read, write and delete objects in this bucket.",
            ),
            ("RequestTimeTooSkewed", _) => trouble("This computer's clock is wrong.", "Set the time, then try again."),
            ("AuthorizationHeaderMalformed" | "PermanentRedirect" | "TemporaryRedirect" | "InvalidRegion", _)
            | (_, 300..=399) => trouble(format!("{bucket} is in another region."), "Check the region and the address."),
            _ => trouble(
                format!("The storage server refused to {doing}: {}", message.unwrap_or(&format!("error {status}"))),
                "Check the bucket's settings.",
            ),
        }
    }
}

impl Route for S3 {
    fn list(&self) -> Result<Vec<String>> {
        let names =
            self.pages(&self.prefix, "", |page| page.contents.into_iter().map(|object| object.key).collect())?;
        Ok(names.iter().filter_map(|name| name.strip_prefix(&self.prefix)).map(str::to_owned).collect())
    }

    fn get(&self, name: &str) -> Result<Vec<u8>> {
        let name = format!("{}{name}", self.prefix);
        let url = self.bucket.get_object(Some(&self.credentials), &name).sign(SIGNED_FOR);
        self.finish(self.agent.get(url.as_str()).call(), "read")
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        for (name, bytes) in put {
            let name = format!("{}{name}", self.prefix);
            let url = self.bucket.put_object(Some(&self.credentials), &name).sign(SIGNED_FOR);
            self.finish(self.agent.put(url.as_str()).send(bytes.as_slice()), "write")?;
        }
        for name in delete {
            let name = format!("{}{name}", self.prefix);
            let url = self.bucket.delete_object(Some(&self.credentials), &name).sign(SIGNED_FOR);
            self.finish(self.agent.delete(url.as_str()).call(), "delete")?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use axum::body::Bytes;
    use axum::extract::{Request, State};
    use axum::http::{Method, StatusCode};
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    type Objects = Arc<Mutex<BTreeMap<String, Bytes>>>;

    pub fn key(endpoint: &str) -> Key {
        let [bucket, key, secret] = ["mine", "id", "secret"].map(str::to_owned);
        Key { endpoint: endpoint.into(), region: "here".into(), bucket, key, secret, virtual_host: false }
    }

    /// A tiny S3: path style, one bucket, two objects to a page. It signs every request again with the right secret
    /// and compares.
    async fn answer(State(objects): State<Objects>, request: Request) -> (StatusCode, Vec<u8>) {
        let refuse = |code: &str| (StatusCode::FORBIDDEN, format!("<Error><Code>{code}</Code></Error>").into_bytes());
        let host = request.headers()["host"].to_str().unwrap().to_owned();
        let url: String = format!("http://{host}{}", request.uri());
        let query: BTreeMap<String, String> =
            serde_json::from_value(axum::extract::Query::<serde_json::Value>::try_from_uri(request.uri()).unwrap().0)
                .unwrap();
        let time = jiff::civil::DateTime::strptime("%Y%m%dT%H%M%SZ", &query["X-Amz-Date"]).unwrap();
        let time = jiff::tz::TimeZone::UTC.to_timestamp(time).unwrap();
        let s3 = S3::open(&key(&format!("http://{host}")), &Id::default()).unwrap();
        let (bucket, who) = (&s3.bucket, Some(&s3.credentials));
        let Some(path) = request.uri().path().strip_prefix("/mine/") else { return refuse("NoSuchBucket") };
        let path = path.to_owned();
        let method = request.method().clone();
        let signed = match method {
            Method::PUT => bucket.put_object(who, &path).sign_with_time(SIGNED_FOR, &time),
            Method::DELETE => bucket.delete_object(who, &path).sign_with_time(SIGNED_FOR, &time),
            _ if !path.is_empty() => bucket.get_object(who, &path).sign_with_time(SIGNED_FOR, &time),
            _ => {
                let mut list = bucket.list_objects_v2(who);
                list.with_prefix(query["prefix"].clone());
                query.get("delimiter").inspect(|text| list.with_delimiter(text.to_string()));
                query.get("continuation-token").inspect(|text| list.with_continuation_token(text.to_string()));
                list.sign_with_time(SIGNED_FOR, &time)
            }
        };
        if signed.as_str() != url {
            return refuse("SignatureDoesNotMatch");
        }
        let body = axum::body::to_bytes(request.into_body(), 1 << 20).await.unwrap();
        let mut objects = objects.lock().unwrap();
        match method {
            Method::PUT => drop(objects.insert(path, body)),
            Method::DELETE => drop(objects.remove(&path)),
            _ if !path.is_empty() => {
                return objects.get(&path).map_or(refuse("NoSuchKey"), |bytes| (StatusCode::OK, bytes.to_vec()));
            }
            _ => {
                let after = query.get("continuation-token").cloned().unwrap_or_default();
                let mut names = objects.keys().filter(|name| name.starts_with(&query["prefix"]) && **name > after);
                let page: Vec<_> = names.by_ref().take(2).collect();
                let mut xml = r#"<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#.to_owned();
                if names.next().is_some() {
                    let last = page.last().unwrap();
                    xml += &format!(
                        "<IsTruncated>true</IsTruncated><NextContinuationToken>{last}</NextContinuationToken>"
                    );
                }
                for name in page {
                    xml += &match query.get("delimiter") {
                        None => format!("<Contents><Key>{name}</Key></Contents>"),
                        Some(_) => {
                            let vault = name.split('/').nth(1).unwrap();
                            format!("<CommonPrefixes><Prefix>nightbook/{vault}/</Prefix></CommonPrefixes>")
                        }
                    };
                }
                return (StatusCode::OK, (xml + "</ListBucketResult>").into_bytes());
            }
        }
        (StatusCode::OK, Vec::new())
    }

    pub fn server() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let app = axum::Router::new().fallback(answer).with_state(Objects::default());
                axum::serve(tokio::net::TcpListener::from_std(listener).unwrap(), app).await.unwrap();
            })
        });
        format!("http://{address}")
    }

    #[test]
    fn lists_reads_writes_and_deletes() {
        let (server, vault) = (server(), Id::random());
        let s3 = S3::open(&key(&server), &vault).unwrap();
        let blobs: Vec<_> = (1..=5).map(|epoch| (format!("roster/{epoch}"), vec![epoch; 1000])).collect();
        s3.change(&blobs, &[]).unwrap();
        assert_eq!(s3.list().unwrap(), blobs.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>());
        assert_eq!(s3.get("roster/3").unwrap(), vec![3; 1000]);
        assert!(s3.vaults().unwrap().contains(&vault));
        s3.change(&[], &["roster/3".into(), "roster/9".into()]).unwrap();
        assert_eq!(s3.list().unwrap().len(), 4);
        assert!(s3.get("roster/3").is_err());
    }

    #[test]
    fn explains_a_refusal() {
        let server = server();
        let wrong = Key { secret: "wrong".into(), ..key(&server) };
        let error = S3::open(&wrong, &Id::random()).unwrap().list().unwrap_err();
        assert_eq!(error.to_string(), "The storage server does not know this key.");
        let wrong = Key { bucket: "other".into(), ..key(&server) };
        let error = S3::open(&wrong, &Id::random()).unwrap().list().unwrap_err();
        assert_eq!(error.to_string(), "There is no bucket named other.");
        let error = S3::open(&key("http://127.0.0.1:1"), &Id::random()).unwrap().list().unwrap_err();
        assert!(error.to_string().starts_with("The storage server cannot be reached"));
        assert!(S3::open(&key("ftp://x"), &Id::random()).is_err());
    }
}
