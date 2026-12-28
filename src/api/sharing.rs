//! The part of the local API that is about sharing with other computers.

use super::Missing;
use crate::{
    app::App,
    record::Id,
    share::{Engine, S3Key, Where},
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::collections::HashMap;

/// `parts` is what follows `/api/sharing/`. What only reads is answered at once; the rest may wait for the network.
pub fn handle(app: &App, method: &str, parts: &[&str], query: &HashMap<String, String>, body: &Value) -> Result<Value> {
    let share = &app.share;
    let text = |name: &str| body[name].as_str().map(str::trim).filter(|value| !value.is_empty());
    let bucket = || -> Result<Option<S3Key>> {
        Ok(Some(&body["s3"]).filter(|s3| s3.is_object()).map(|s3| serde_json::from_value(s3.clone())).transpose()?)
    };
    // What is asked before something that cannot be undone has to be answered. A missing answer is none.
    let said = |value: Option<bool>, what: &str| value.with_context(|| format!("`{what}` must be true or false"));
    let flag = |name: &str| query.get(name).and_then(|value| value.parse::<bool>().ok());
    // The person goes on without what cannot be read.
    let anyway = body["anyway"] == true || flag("anyway") == Some(true);
    let mut answer = json!({});
    match (method, parts) {
        ("GET", []) => {
            return Ok(json!({"sharing": share.sharing(), "offers": share.offers(), "pairing": share.pairing()}));
        }
        ("GET", ["pairing"]) => return Ok(json!(share.pairing())),
        ("POST", ["now"]) => {}
        ("POST", ["routes"]) => {
            let kind = text("kind").context("Which way?")?;
            answer = json!({"stays": share.add_route(kind, text("value"), bucket()?, anyway)?});
        }
        ("DELETE", ["routes", id]) => answer = json!({"stays": share.remove_route(&known(id)?, anyway)?}),
        ("DELETE", ["computers", id]) => {
            answer = json!({"signOut": share.remove_computer(&known(id)?, said(flag("have"), "have")?)?});
        }
        ("POST", ["owner"]) => share.answer_owner(said(body["accept"].as_bool(), "accept")?)?,
        ("POST", ["former"]) => {
            share
                .answer_former(&known(text("id").context("Which computer?")?)?, said(body["add"].as_bool(), "add")?)?;
            app.tell("memory");
        }
        ("POST", ["check"]) => {
            Engine::check_words(text("words").context("Enter the 24 words")?)?;
            return Ok(answer);
        }
        ("POST", ["recovery"]) => return Ok(json!({"words": share.recovery_words()?})),
        ("POST", ["recovery", "saved"]) => share.recovery_saved()?,
        ("POST", ["recover"]) => {
            let words = text("words").context("Enter the 24 words")?;
            let place = Where { kind: text("kind"), value: text("value"), s3: bucket()? };
            if body["sure"] != true {
                return Ok(json!({"found": share.find(words, place)?}));
            }
            let vault = known(text("vault").context("Which memory?")?)?;
            let keep: Vec<Id> =
                serde_json::from_value(body["keep"].clone()).context("`keep` is a list of computers")?;
            answer = json!(share.take_over(words, place, &vault, &keep, anyway)?);
            app.tell("memory");
        }
        ("POST", ["invite"]) => answer = json!(share.invite()?),
        ("POST", ["join"]) => {
            let code = text("code").context("Paste the code first")?;
            answer = json!(share.join(code, text("value"), bucket()?, anyway)?);
        }
        ("POST", ["answer"]) => share.answer(said(body["same"].as_bool(), "same")?)?,
        _ => bail!(Missing(format!("There is nothing at sharing/{}", parts.join("/")))),
    }
    app.tell("sharing");
    app.share_soon();
    Ok(answer)
}

fn known(id: &str) -> Result<Id> {
    Id::parse(id).with_context(|| Missing(format!("There is nothing with the id {id}")))
}
