//! The part of the local API that is about sharing with other computers.

use crate::{
    app::App,
    record::Id,
    share::{Engine, S3Key},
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
    let mut answer = json!({});
    match (method, parts) {
        ("GET", []) => {
            return Ok(json!({"sharing": share.sharing(), "offers": share.offers(), "pairing": share.pairing()}));
        }
        ("GET", ["pairing"]) => return Ok(json!(share.pairing())),
        ("POST", ["now"]) => {}
        ("POST", ["routes"]) => share.add_route(text("kind").context("Which way?")?, text("value"), bucket()?)?,
        ("DELETE", ["routes", id]) => {
            share.remove_route(&known(id)?, query.get("clean").is_some_and(|clean| clean == "true"))?;
        }
        ("DELETE", ["computers", id]) => share.remove_computer(&known(id)?)?,
        ("POST", ["check"]) => {
            Engine::check_words(text("words").context("Enter the 24 words")?)?;
            return Ok(answer);
        }
        ("POST", ["recovery"]) => return Ok(json!({"words": share.recovery_words()?})),
        ("POST", ["recovery", "saved"]) => share.recovery_saved()?,
        ("POST", ["recover"]) => {
            let words = text("words").context("Enter the 24 words")?;
            share.recover(words, text("kind").context("Where is the memory?")?, text("value"), bucket()?)?;
            app.tell("memory");
        }
        ("POST", ["invite"]) => answer = json!(share.invite()?),
        ("POST", ["join"]) => {
            answer = json!(share.join(text("code").context("Paste the code first")?, text("value"), bucket()?)?);
        }
        ("POST", ["answer"]) => share.answer(body["same"] == true)?,
        _ => bail!("There is nothing at sharing/{}", parts.join("/")),
    }
    app.tell("sharing");
    app.share_soon();
    Ok(answer)
}

fn known(id: &str) -> Result<Id> {
    Id::parse(id).with_context(|| format!("There is nothing with the id {id}"))
}
