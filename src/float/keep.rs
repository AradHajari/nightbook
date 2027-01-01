use crate::{app::App, recall::lock, record::now};
use std::{future::pending, process::Stdio};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, ChildStdin, Command},
};

/// A call that is older is not news any more, in milliseconds.
const NEWS: i64 = 10_000;

/// Starts the window when an agent did something the person may want to see, and ends it when they turn it off. There
/// is never more than one, and it ends with this process, because then nobody holds the other end of its input.
pub async fn keep(app: &App, command: impl Fn() -> Command, address: impl Fn() -> String) {
    let mut window: Option<(Child, ChildStdin)> = None;
    // The call it was started for. If it breaks, that does not start it again.
    let mut cause = 0;
    loop {
        let ended = async {
            match &mut window {
                Some((child, _)) => drop(child.wait().await),
                None => pending().await,
            }
        };
        let is_over = tokio::select! {
            _ = app.for_float.notified() => false,
            _ = ended => true,
        };
        let newest = lock(&app.activity).iter().find(|did| did.is_worth_showing()).map_or(0, |did| did.at);
        let is_wanted = {
            let settings = lock(&app.settings);
            settings.floating && settings.floating_after <= now()
        };
        if is_over || !is_wanted {
            window = None;
        }
        if window.is_none() && is_wanted && newest > cause && now() - newest < NEWS {
            cause = newest;
            window = start(command(), &address()).await.inspect_err(|error| eprintln!("Floating window: {error}")).ok();
        }
    }
}

async fn start(mut command: Command, address: &str) -> std::io::Result<(Child, ChildStdin)> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::null()).kill_on_drop(true).spawn()?;
    let mut input = child.stdin.take().expect("its input was asked for");
    input.write_all(format!("{address}\n").as_bytes()).await?;
    Ok((child, input))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{
        app::{Activity, Named},
        home::Home,
        record::Id,
    };
    use std::{path::Path, sync::Arc, time::Duration};

    /// Stands in for the window: writes down when it starts, and stays until its input ends.
    fn stand_in(log: &Path, script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("read address; echo \"$address\" >> \"$0\"; {script}")]).arg(log);
        command
    }

    fn saved(app: &App) {
        app.did(Activity {
            id: Id::random(),
            at: now(),
            tool: "remember",
            agent: "codex".into(),
            notes: vec![Named { id: Id::random(), title: "Uses pnpm".into(), place: vec!["Me".into()] }],
            near: false,
            known: false,
            plan: None,
            process: None,
        });
    }

    async fn settle() {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    async fn run(script: &'static str, test: impl AsyncFnOnce(&App, &dyn Fn() -> usize)) {
        let folder = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open(Home::at(folder.path().into()).unwrap()).unwrap());
        let log = folder.path().join("started");
        let keeping = tokio::spawn({
            let (app, log) = (app.clone(), log.clone());
            async move { keep(&app, || stand_in(&log, script), || "http://address".into()).await }
        });
        test(&app, &|| std::fs::read_to_string(&log).unwrap_or_default().lines().count()).await;
        keeping.abort();
    }

    #[tokio::test]
    async fn it_starts_once_and_only_when_it_is_on() {
        run("cat", async |app, starts| {
            saved(app);
            settle().await;
            assert_eq!(starts(), 0);
            app.change_settings(|settings| settings.floating = true).unwrap();
            saved(app);
            saved(app);
            settle().await;
            saved(app);
            settle().await;
            assert_eq!(starts(), 1);
        })
        .await;
    }

    #[tokio::test]
    async fn off_ends_it_and_an_hour_without_it_is_kept() {
        run("cat", async |app, starts| {
            app.change_settings(|settings| settings.floating = true).unwrap();
            saved(app);
            settle().await;
            app.change_settings(|settings| settings.floating_after = now() + 60_000).unwrap();
            settle().await;
            saved(app);
            settle().await;
            assert_eq!(starts(), 1);
            app.change_settings(|settings| settings.floating_after = 0).unwrap();
            saved(app);
            settle().await;
            assert_eq!(starts(), 2);
        })
        .await;
    }

    #[tokio::test]
    async fn one_that_breaks_comes_back_with_the_next_call_only() {
        run("exit 1", async |app, starts| {
            app.change_settings(|settings| settings.floating = true).unwrap();
            saved(app);
            settle().await;
            assert_eq!(starts(), 1);
            saved(app);
            settle().await;
            assert_eq!(starts(), 2);
        })
        .await;
    }
}
