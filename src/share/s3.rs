//! Blobs as objects under `nightbook/<vault>/` in a bucket that speaks S3.

use super::{Entry, Route, limits, trouble};
use crate::record::Id;
use anyhow::{Context, Result, bail, ensure};
use data_encoding::BASE64;
use md5::{Digest, Md5};
use rusty_s3::actions::{ListObjectsV2, list_objects_v2::ListObjectsContent};
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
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
        let bad = || trouble("This is not the address of a storage server.", "It looks like https://s3.example.com.");
        let endpoint = key.endpoint.trim().trim_end_matches('/');
        let endpoint = if endpoint.contains("://") { endpoint.to_owned() } else { format!("https://{endpoint}") };
        let url: ureq::http::Uri = endpoint.parse().map_err(|_| bad())?;
        ensure!(url.host().is_some() && !endpoint.contains(['@', '?', '#']), bad());
        ensure!(
            url.scheme_str() == Some("https") || url.host().is_some_and(is_near),
            trouble("The way to this storage server is not encrypted.", "Use an address that begins with https://.")
        );
        let style = if key.virtual_host { UrlStyle::VirtualHost } else { UrlStyle::Path };
        let region = if key.region.is_empty() { "auto".to_owned() } else { key.region.clone() };
        let bucket = Bucket::new(endpoint.parse().map_err(|_| bad())?, style, key.bucket.clone(), region);
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_global(Some(Duration::from_secs(600)))
            .build();
        Ok(S3 {
            bucket: bucket.map_err(|_| bad())?,
            credentials: Credentials::new(key.key.trim(), key.secret.trim()),
            prefix: format!("nightbook/{vault}/"),
            agent: agent.into(),
        })
    }

    /// The vaults in this bucket, whichever one this was opened for.
    pub fn vaults(&self) -> Result<Vec<Id>> {
        let found =
            self.pages("nightbook/", "/", |page| page.common_prefixes.into_iter().map(|p| p.prefix).collect())?;
        Ok(found.iter().filter_map(|folder| Id::parse(folder.split('/').nth(1)?)).collect())
    }

    fn pages<T>(
        &self,
        prefix: &str,
        delimiter: &str,
        read: impl Fn(rusty_s3::actions::ListObjectsV2Response) -> Vec<T>,
    ) -> Result<Vec<T>> {
        let (mut found, mut next) = (Vec::new(), None::<String>);
        // Each page has a thousand names. A list that we do not read to its end would look like all.
        for _ in 0..2 * limits::LISTED / 1000 {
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
            found.extend(read(page));
            if next.is_none() {
                return Ok(found);
            }
        }
        bail!("the storage server never ends its list")
    }

    fn finish(&self, answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>, doing: &str) -> Result<Vec<u8>> {
        let mut answer = answer.map_err(|e| {
            trouble(format!("The storage server cannot be reached ({e})."), "Check its address and the connection.")
        })?;
        let body = answer.body_mut().with_config().limit(limits::BLOB).read_to_vec()?;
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

/// Whether a server is this computer, or one at home where many have no certificate.
fn is_near(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => host == "localhost" || host.ends_with(".local"),
    }
}

impl Route for S3 {
    fn list(&self) -> Result<Vec<Entry>> {
        let objects = self.pages(&self.prefix, "", |page| page.contents)?;
        let entry = |object: &ListObjectsContent| {
            let (name, tag) =
                (object.key.strip_prefix(&self.prefix)?.to_owned(), object.etag.clone().unwrap_or_default());
            Some(Entry { name, tag, size: object.size })
        };
        Ok(objects.iter().filter_map(entry).collect())
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let name = format!("{}{name}", self.prefix);
        let url = self.bucket.get_object(Some(&self.credentials), &name).sign(SIGNED_FOR);
        let answer = self.agent.get(url.as_str()).call();
        if answer.as_ref().is_ok_and(|answer| answer.status() == 404) {
            return Ok(None);
        }
        self.finish(answer, "read").map(Some)
    }

    fn change(&self, put: &[(String, Vec<u8>)], delete: &[String]) -> Result<()> {
        for (name, bytes) in put {
            let name = format!("{}{name}", self.prefix);
            let url = self.bucket.put_object(Some(&self.credentials), &name).sign(SIGNED_FOR);
            // The server refuses what changed on the way. This is the one checksum that all of them say they know.
            let sum = BASE64.encode(&Md5::digest(bytes));
            self.finish(self.agent.put(url.as_str()).header("content-md5", sum).send(bytes.as_slice()), "write")?;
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

    /// Every request, by server and method. A list is a GET without a name.
    static ASKED: Mutex<Vec<(String, &str)>> = Mutex::new(Vec::new());

    /// How often a server was asked to list or store, and how often to read. The first costs ten times as much.
    pub fn asked(server: &str) -> [usize; 2] {
        let asked = ASKED.lock().unwrap();
        let count = |kinds: &[&str]| asked.iter().filter(|(to, kind)| to == server && kinds.contains(kind)).count();
        [count(&["LIST", "PUT"]), count(&["GET"])]
    }

    pub fn key(endpoint: &str) -> Key {
        let [bucket, key, secret] = ["mine", "id", "secret"].map(str::to_owned);
        Key { endpoint: endpoint.into(), region: "here".into(), bucket, key, secret, virtual_host: false }
    }

    /// A tiny S3: path style, one bucket, five objects to a page. It signs every request again with the right secret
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
        let kind = match method {
            Method::PUT => "PUT",
            Method::DELETE => "DELETE",
            // Five names are on a page here, and a thousand in a real one.
            _ if query.contains_key("continuation-token") => "MORE",
            _ if path.is_empty() => "LIST",
            _ => "GET",
        };
        ASKED.lock().unwrap().push((format!("http://{host}"), kind));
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
        let sum = request.headers().get("content-md5").cloned();
        let body = axum::body::to_bytes(request.into_body(), 1 << 20).await.unwrap();
        if method == Method::PUT && sum.is_none_or(|sum| sum != BASE64.encode(&Md5::digest(&body))) {
            return refuse("BadDigest");
        }
        let mut objects = objects.lock().unwrap();
        match method {
            Method::PUT => drop(objects.insert(path, body)),
            Method::DELETE => drop(objects.remove(&path)),
            _ if !path.is_empty() => {
                let nothing = || (StatusCode::NOT_FOUND, b"<Error><Code>NoSuchKey</Code></Error>".to_vec());
                return objects.get(&path).map_or_else(nothing, |bytes| (StatusCode::OK, bytes.to_vec()));
            }
            _ => {
                let after = query.get("continuation-token").cloned().unwrap_or_default();
                let mut names = objects.keys().filter(|name| name.starts_with(&query["prefix"]) && **name > after);
                let page: Vec<_> = names.by_ref().take(5).collect();
                let mut xml = r#"<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#.to_owned();
                if names.next().is_some() {
                    let last = page.last().unwrap();
                    xml += &format!(
                        "<IsTruncated>true</IsTruncated><NextContinuationToken>{last}</NextContinuationToken>"
                    );
                }
                for name in page {
                    xml += &match query.get("delimiter") {
                        None => {
                            let (tag, size) = (super::super::hash(&objects[name]), objects[name].len());
                            format!(
                                "<Contents><Key>{name}</Key><ETag>{tag}</ETag><LastModified>x</LastModified><Size>{size}</Size></Contents>"
                            )
                        }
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
        let folder = format!("{}.{:016}", Id::random(), 0);
        let name = |n: u8| format!("{folder}/roster.{n:016}");
        let blobs: Vec<_> = (1..=5).map(|n| (name(n), vec![n; 1000])).collect();
        s3.change(&blobs, &[]).unwrap();
        let list = s3.list().unwrap();
        assert!(list.iter().map(|entry| &entry.name).eq(blobs.iter().map(|(name, _)| name)));
        assert!(list.iter().all(|entry| entry.size == Some(1000)));
        s3.change(&[(name(2), vec![9])], &[]).unwrap();
        let changed: Vec<_> = s3.list().unwrap().into_iter().zip(list).filter(|(new, old)| new != old).collect();
        assert!(changed.len() == 1 && changed[0].0.name == name(2), "a tag stays as long as the content");
        assert_eq!(s3.get(&name(3)).unwrap(), Some(vec![3; 1000]));
        assert!(s3.vaults().unwrap().contains(&vault));
        s3.change(&[], &[name(3), name(9)]).unwrap();
        assert_eq!(s3.list().unwrap().len(), 4);
        assert_eq!(s3.get(&name(3)).unwrap(), None);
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
    }

    #[test]
    fn a_key_only_goes_where_nobody_can_read_it_on_the_way() {
        let open = |endpoint: &str| S3::open(&key(endpoint), &Id::random());
        for good in [
            "https://s3.example.com",
            "s3.example.com",
            "http://192.168.1.5:9000",
            "http://nas.local",
            "http://[::1]:9000",
        ] {
            assert!(open(good).is_ok(), "{good}");
        }
        for bad in
            ["http://s3.example.com", "http://8.8.8.8", "https://me@s3.example.com", "https://a.b/?x", "ftp://x", ""]
        {
            assert!(open(bad).is_err(), "{bad}");
        }
    }
}
