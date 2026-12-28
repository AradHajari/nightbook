//! Adding a computer. The owner makes a code and answers whoever uses it; the new one joins with it. Both talk through the
//! ways in the code, each in a thread of its own, while the person compares the numbers.

use super::super::keys::Secret;
use super::super::pair::{self, Agreed, Code, Info, Welcome, Yes};
use super::super::place::Place;
use super::super::roster::Member;
use super::super::vault::{Mark, State, Used, Vault, uptime};
use super::super::{Trouble, hash, lock, s3, trouble};
use super::{Engine, Pairing, Stage, Step, View, Work};
use crate::record::{Id, now};
use anyhow::{Result, bail, ensure};
use std::sync::Arc;
use std::thread;
use vodozemac::sas::Sas;

/// A conversation with a computer that is to be added, or with the owner.
struct Talk {
    role: &'static str,
    code: Id,
    vault: Id,
    places: Vec<Used>,
    until: i64,
}

impl Engine {
    /// Makes a code for a new computer, and waits for that computer in the background.
    pub fn invite(self: &Arc<Self>) -> Result<Pairing> {
        let work = &mut *lock(&self.work);
        let vault = self.owned(work)?;
        let places = vault.state.places.clone();
        ensure!(!places.is_empty(), trouble("Sharing is off.", "Choose where to share first."));
        let (code, sas, until) = (Id::random(), Sas::new(), now() + self.patience);
        let me = Member::new(&vault.keys, &self.name);
        let name = me.name.clone();
        let info = Info::write(&code, vault.id(), (me, None), &sas, &vault.blob()?.1)?;
        let hints = places.iter().map(|used| used.place.hint(&self.home)).collect();
        let (id, vault_id, owner) = (code.clone(), vault.id().clone(), hash(&info));
        let text = Code { id, vault: vault_id, owner, name, expires: until, places: hints };
        let talk = Talk { role: "owner", code, vault: vault.id().clone(), places, until };
        let pairing = self.begin(&talk, Some(text.write()?));
        self.talk(talk, move |engine, talk| engine.host(talk, &info, sas));
        Ok(pairing)
    }

    /// Answers a code on the new computer. `value` is a folder and `s3` a key, for a code that names a place which this
    /// computer cannot find or open by itself.
    pub fn join(
        self: &Arc<Self>,
        code: &str,
        value: Option<&str>,
        s3: Option<s3::Key>,
        anyway: bool,
    ) -> Result<Pairing> {
        let code = Code::read(code)?;
        let work = &mut *lock(&self.work);
        self.may_leave(work, &code.vault, anyway)?;
        ensure!(
            lock(&self.view).talk.as_ref() != Some(&code.id),
            trouble("This code is from this computer.", "Paste it on the other one.")
        );
        let found = code.places.iter().map(|hint| Place::follow(hint, &code.vault, value, s3.as_ref(), &self.home));
        let (places, errors): (Vec<_>, Vec<_>) = found.partition(Result::is_ok);
        let places: Vec<_> = places.into_iter().flatten().map(|place| Used::new(place, None)).collect();
        let mut visits = self.listed(&mut work.server, &places, &code.vault, true);
        // Any one route is enough to meet.
        let failed = |id: &Id| visits.iter().any(|visit| visit.place == *id && visit.error.is_some());
        let usable: Vec<_> = places.iter().filter(|used| !failed(&used.id)).cloned().collect();
        if usable.is_empty() {
            let first = visits.iter().find_map(|visit| visit.error.clone()).map(anyhow::Error::from);
            bail!(first.or(errors.into_iter().find_map(Result::err)).unwrap_or_else(pair::strange));
        }
        // A cloud can still show some of them after they were deleted.
        let mut messages = (1..=4).map(|n| message(&code.id, n));
        ensure!(
            !messages.any(|message| visits.iter_mut().any(|visit| visit.get(&message).is_some())),
            trouble("This code was used on another computer.", "Make a new code.")
        );
        let (id, vault) = (code.id.clone(), code.vault.clone());
        let talk = Talk { role: "new", code: id, vault, places: usable, until: code.expires };
        let pairing = self.begin(&talk, None);
        self.talk(talk, move |engine, talk| engine.guest(talk, &code));
        Ok(pairing)
    }

    /// Leads a conversation in the background.
    fn talk(self: &Arc<Self>, talk: Talk, lead: impl FnOnce(&Engine, &Talk) -> Result<()> + Send + 'static) {
        let engine = self.clone();
        #[cfg(test)]
        let clocks = (crate::record::SKEW.get(), super::super::vault::AWAKE.get());
        thread::spawn(move || {
            #[cfg(test)]
            {
                crate::record::SKEW.set(clocks.0);
                super::super::vault::AWAKE.set(clocks.1);
            }
            let result = lead(&engine, &talk);
            engine.end(&talk, result);
        });
    }

    /// The person compared the numbers. `false` also gives up before and after that, until the new computer is added.
    pub fn answer(&self, same: bool) -> Result<()> {
        let mut view = lock(&self.view);
        let ready = if same { &[Stage::Compare][..] } else { &[Stage::Waiting, Stage::Compare, Stage::Finishing] };
        ensure!(ready.contains(&view.pairing.stage), trouble("There is nothing to compare now.", "Make a new code."));
        ensure!(
            view.step != Step::Added,
            match view.pairing.role {
                "owner" => trouble("Too late, the other computer is added.", "Remove it in the list of computers."),
                _ => trouble("Too late, this computer is added.", "Remove it on the owner's computer."),
            }
        );
        view.answer = Some(same);
        if same {
            view.pairing.stage = Stage::Finishing;
        } else if view.pairing.stage == Stage::Compare {
            let text = "You said no, so nothing was shared.";
            let help =
                "If the numbers differ, somebody may have changed the code on its way. Make a new code to try again.";
            view.fail(trouble(text, help));
        } else {
            let step = view.step;
            view.fail(stopped("Stopped here.", step));
        }
        self.answered.notify_all();
        (self.tell)();
        Ok(())
    }

    /// The owner's side of a conversation.
    fn host(&self, talk: &Talk, info: &[u8], sas: Sas) -> Result<()> {
        // The first one to answer. Our key goes out only now, so nobody could choose theirs to fit it.
        let theirs = self.wait(talk, talk.until, Some(1))?;
        let new = Info::read(&theirs, &talk.code, &talk.vault)?;
        ensure!(new.bound == hash(info), pair::strange());
        // By the name in our list, or the person would say yes to what somebody else calls it.
        let replaced = self.owned(&mut lock(&self.work))?.replaceable(new.was.as_ref()).cloned();
        self.send(talk, 2, info)?;
        let agreed = Agreed::new(sas, &new, info, &theirs)?;
        let name = replaced.as_ref().map(|replaced| replaced.name.clone());
        self.update(talk, |view| view.pairing.replaces = name);
        self.compare(talk, &agreed, None)?;
        let yes = self.wait(talk, now() + self.patience, Some(3))?;
        let work = &mut *lock(&self.work);
        let member = Yes::read(&yes, &agreed, &new, &self.owned(work)?.keys)?;
        self.update(talk, |view| view.pairing.other = Some(member.name.clone()));
        // Perhaps it wrote something as the one that it was. What cannot be read now, the person hears of later.
        let _ = self.round(work, |_, _| true);
        self.read_lists(work, &[])?;
        self.decide(work, talk)?;
        let vault = self.owned(work)?;
        vault.add_member(member, replaced.as_ref().map(|replaced| &replaced.id))?;
        let blob = vault.blob()?.0;
        self.round(work, |_, _| true)?;
        self.send_with(work, talk, 4, &Welcome::write(&blob, &agreed)?)
    }

    /// The new computer's side.
    fn guest(&self, talk: &Talk, code: &Code) -> Result<()> {
        let (sas, secret) = (Sas::new(), Secret::new());
        let keys = secret.open()?;
        let me = Member::new(&keys, &self.name);
        let name = me.name.clone();
        let was = Mark::last(&self.folder, &self.store, &talk.vault)?;
        let info = Info::write(&talk.code, &talk.vault, (me, was), &sas, &code.owner)?;
        self.send(talk, 1, &info)?;
        let theirs = self.wait(talk, talk.until, Some(2))?;
        ensure!(hash(&theirs) == code.owner, pair::strange());
        let owner = Info::read(&theirs, &talk.code, &talk.vault)?;
        let agreed = Agreed::new(sas, &owner, &theirs, &info)?;
        self.compare(talk, &agreed, Some(code.name.clone()))?;
        self.update(talk, |view| view.step = Step::Agreed);
        self.send(talk, 3, &Yes::write(&name, &agreed, &owner)?)?;
        // The owner first gives the ways everything we may read now.
        let welcome = self.wait(talk, now() + 4 * self.patience, Some(4))?;
        let (roster, blob) = Welcome::read(&welcome, &agreed, &owner, &keys)?;

        let mut work = lock(&self.work);
        self.decide(&mut work, talk)?;
        let mut state = State::new(&self.folder, &self.store, secret, &talk.vault, &blob)?;
        (state.places, state.goodbyes) = (talk.places.clone(), self.leave(&mut work, &talk.vault)?);
        let vault = || Vault::join(&self.folder, self.store.clone(), state, roster);
        let stays = self.enter(&mut work, &talk.vault, vault)?;
        drop(work);
        // It is in now, and what a round could not do shows beside its ways.
        let _ = self.sync();
        self.update(talk, |view| view.pairing.stays = stays);
        let visits = self.visits(&mut lock(&self.work).server, &talk.places, &talk.vault, true);
        let messages: Vec<_> = (1..=4).map(|n| message(&talk.code, n)).collect();
        // What stays behind goes after an hour.
        visits.iter().for_each(|visit| drop(visit.change(&[], &messages)));
        Ok(())
    }

    /// Shows the numbers and waits until the person says they are the same.
    fn compare(&self, talk: &Talk, agreed: &Agreed, other: Option<String>) -> Result<()> {
        self.update(talk, |view| {
            view.pairing.stage = Stage::Compare;
            view.pairing.numbers = Some(agreed.numbers());
            view.pairing.other = other;
        });
        self.wait(talk, now() + self.patience, None).map(drop)
    }

    fn begin(&self, talk: &Talk, code: Option<String>) -> Pairing {
        let (role, expires) = (talk.role, Some(talk.until));
        let pairing = Pairing { stage: Stage::Waiting, role, code, expires, ..Pairing::default() };
        let mut view = lock(&self.view);
        (view.pairing, view.talk) = (pairing.clone(), Some(talk.code.clone()));
        (view.answer, view.step) = (None, Step::Open);
        (self.tell)();
        pairing
    }

    fn end(&self, talk: &Talk, result: Result<()>) {
        if result.is_err() {
            // So that the other computer does not wait in vain.
            let _ = self.send(talk, 0, b"stop");
        }
        self.update(talk, |view| match result {
            Ok(()) => view.pairing.stage = Stage::Done,
            Err(e) => view.fail(e),
        });
    }

    /// Shows how a conversation goes on, if it does.
    fn update(&self, talk: &Talk, change: impl FnOnce(&mut View)) {
        let mut view = lock(&self.view);
        if may_go_on(&view, talk).is_ok() {
            change(&mut view);
            (self.tell)();
        }
    }

    /// The last moment to stop, for the person here and on the other computer. After that it is added.
    fn decide(&self, work: &mut Work, talk: &Talk) -> Result<()> {
        self.receive(work, talk, None)?;
        let mut view = lock(&self.view);
        may_go_on(&view, talk)?;
        view.step = Step::Added;
        Ok(())
    }

    /// Waits for a message, or for the person's answer if none is named.
    fn wait(&self, talk: &Talk, until: i64, wanted: Option<u8>) -> Result<Vec<u8>> {
        let is_yes = |view: &View| wanted.is_none() && view.answer == Some(true);
        // Somebody can set the clock, and after an hour the messages go.
        let end = uptime() + 4 * self.patience;
        loop {
            {
                let view = lock(&self.view);
                may_go_on(&view, talk)?;
                if is_yes(&view) {
                    return Ok(Vec::new());
                }
            }
            ensure!(now() < until && uptime() < end, pair::expired());
            if let Some(bytes) = self.receive(&mut lock(&self.work), talk, wanted)? {
                return Ok(bytes);
            }
            let waits = |view: &mut View| may_go_on(view, talk).is_ok() && !is_yes(view);
            drop(self.answered.wait_timeout_while(lock(&self.view), self.pause, waits));
        }
    }

    fn receive(&self, work: &mut Work, talk: &Talk, wanted: Option<u8>) -> Result<Option<Vec<u8>>> {
        if talk.role == "owner" {
            // Somebody may have taken over meanwhile.
            self.owned(work)?;
        }
        let mut visits = self.listed(&mut work.server, &talk.places, &talk.vault, true);
        if visits.iter_mut().any(|visit| visit.get(&message(&talk.code, 0)).is_some()) {
            bail!(stopped("The other computer stopped.", lock(&self.view).step));
        }
        Ok(wanted.and_then(|n| visits.iter_mut().find_map(|visit| visit.get(&message(&talk.code, n)))))
    }

    fn send(&self, talk: &Talk, n: u8, bytes: &[u8]) -> Result<()> {
        self.send_with(&mut lock(&self.work), talk, n, bytes)
    }

    fn send_with(&self, work: &mut Work, talk: &Talk, n: u8, bytes: &[u8]) -> Result<()> {
        let put = [(message(&talk.code, n), bytes.to_vec())];
        let serves = talk.role == "new" || work.vault.as_ref().is_some_and(Vault::may_speak);
        let visits = self.visits(&mut work.server, &talk.places, &talk.vault, serves);
        // On all of them, and one that works is enough.
        let (sent, failed): (Vec<_>, Vec<_>) =
            visits.iter().map(|visit| visit.change(&put, &[])).partition(Result::is_ok);
        failed.into_iter().next().filter(|_| sent.is_empty()).unwrap_or(Ok(()))
    }
}

impl View {
    /// Says why nothing comes of the conversation.
    fn fail(&mut self, why: anyhow::Error) {
        let also = match (self.step, self.pairing.role) {
            (Step::Open, _) => None,
            (Step::Added, "owner") => Some("If the other computer is in the list already, remove it first."),
            _ => Some("If the other computer lists this one already, remove it there."),
        };
        let Trouble { text, help, .. } = Trouble::of(&why);
        let said: Vec<_> = [Some(text), help, also.map(Into::into)].into_iter().flatten().collect();
        (self.pairing.stage, self.pairing.error) = (Stage::Failed, Some(said.join(" ")));
    }
}

/// Unless the person stopped, or began another conversation.
fn may_go_on(view: &View, talk: &Talk) -> Result<()> {
    let goes_on = view.answer != Some(false) && view.talk.as_ref() == Some(&talk.code);
    if goes_on { Ok(()) } else { Err(stopped("Stopped here.", view.step)) }
}

fn stopped(text: &str, step: Step) -> anyhow::Error {
    if step == Step::Open {
        return trouble(format!("{text} Nothing was shared."), "Make a new code to try again.");
    }
    Trouble { text: text.into(), help: None, needs: None }.into()
}

fn message(code: &Id, n: u8) -> String {
    format!("pair/{code}.{n}")
}
