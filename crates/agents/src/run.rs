//! Agents that NOMOJI runs itself. They get the same tools as those that use MCP.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use jiff::Timestamp;
use nomoji_turn::TurnState;
use serde_json::{Value, json};
use thiserror::Error;

use crate::provider::{Answer, Chat, End, ProviderError};
use crate::{AgentConfig, INSTRUCTIONS, ToolError, Toolbox};

/// How many times one run may ask its model.
const MAX_ROUNDS: usize = 100;
/// How many runs to remember.
const KEPT: usize = 20;

/// What an agent was asked to do, and how far it has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: u64,
    /// The agent's id.
    pub agent: String,
    pub intent: String,
    pub state: RunState,
    /// The turn it has or had.
    pub turn: Option<String>,
    pub tokens: u64,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    Running,
    Done,
    Stopped,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Said(String),
    Tool {
        name: String,
        /// The note or whatever else it is for.
        about: Option<String>,
        /// Why it failed.
        error: Option<String>,
    },
    /// It sent something over the network.
    Network {
        at: Timestamp,
        host: String,
    },
}

#[derive(Debug, Error)]
pub enum RunError {
    #[error("this agent is another program, which NOMOJI cannot start")]
    NoModel,
    #[error("this agent is already working on something")]
    Busy,
    #[error("say what it should do")]
    NoIntent,
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Tool(#[from] ToolError),
}

/// Everything that agents are doing in one open vault. Dropping it stops them.
pub struct Runs {
    shared: Arc<Shared>,
}

struct Shared {
    toolbox: Arc<Toolbox>,
    /// Oldest first.
    runs: Mutex<Vec<Arc<Running>>>,
    on_change: Box<dyn Fn() + Send + Sync>,
}

struct Running {
    run: Mutex<Run>,
    stopped: AtomicBool,
    /// Held while it uses the vault, so that it does not once it has been stopped.
    acting: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Runs {
    /// `on_change` is called whenever [`list`](Self::list) has changed.
    pub fn new(toolbox: Arc<Toolbox>, on_change: impl Fn() + Send + Sync + 'static) -> Self {
        let on_change = Box::new(on_change);
        Self { shared: Arc::new(Shared { toolbox, runs: Mutex::default(), on_change }) }
    }

    /// Has an agent do something. Returns at once.
    pub fn start(
        &self,
        agent: &AgentConfig,
        intent: &str,
        key: Option<String>,
    ) -> Result<u64, RunError> {
        let model = agent.model.as_ref().ok_or(RunError::NoModel)?;
        let intent = intent.trim();
        if intent.is_empty() {
            return Err(RunError::NoIntent);
        }
        let tools = self.shared.toolbox.tools_for(&agent.id);
        let mut chat = Chat::new(model, key, system(agent), &tools)?;
        chat.say(intent);
        let mut runs = lock(&self.shared.runs);
        for other in runs.iter() {
            let (theirs, running) = {
                let run = lock(&other.run);
                (run.agent == agent.id, run.state == RunState::Running)
            };
            if theirs && running {
                return Err(RunError::Busy);
            }
            if theirs {
                // It may still be on its way out of the vault.
                drop(lock(&other.acting));
            }
        }
        let id = runs.last().map_or(1, |last| lock(&last.run).id + 1);
        let running = Arc::new(Running {
            run: Mutex::new(Run {
                id,
                agent: agent.id.clone(),
                intent: intent.to_owned(),
                state: RunState::Running,
                turn: None,
                tokens: 0,
                steps: Vec::new(),
            }),
            stopped: AtomicBool::new(false),
            acting: Mutex::default(),
        });
        runs.push(running.clone());
        if runs.len() > KEPT
            && let Some(old) =
                runs.iter().position(|other| lock(&other.run).state != RunState::Running)
        {
            runs.remove(old);
        }
        drop(runs);
        let shared = self.shared.clone();
        let limit = agent.permissions.limits.tokens.into();
        thread::spawn(move || shared.run(&running, chat, limit));
        (self.shared.on_change)();
        Ok(id)
    }

    /// Stops a run and abandons its turn.
    pub fn stop(&self, id: u64) -> Result<(), ToolError> {
        let found = lock(&self.shared.runs).iter().find(|run| lock(&run.run).id == id).cloned();
        let Some(running) = found else { return Ok(()) };
        let agent = {
            let mut run = lock(&running.run);
            if run.state != RunState::Running {
                return Ok(());
            }
            run.state = RunState::Stopped;
            running.stopped.store(true, Ordering::SeqCst);
            run.agent.clone()
        };
        (self.shared.on_change)();
        self.shared.toolbox.stop(&agent, STOPPED)
    }

    /// Stops whatever an agent is doing.
    pub fn stop_agent(&self, agent: &str) -> Result<(), ToolError> {
        let running = self.list().into_iter().filter(|run| run.agent == agent);
        for run in running.collect::<Vec<_>>() {
            self.stop(run.id)?;
        }
        self.shared.toolbox.stop(agent, STOPPED)
    }

    /// Oldest first.
    pub fn list(&self) -> Vec<Run> {
        lock(&self.shared.runs).iter().map(|running| lock(&running.run).clone()).collect()
    }
}

const STOPPED: &str = "The user stopped it.";

impl Drop for Runs {
    fn drop(&mut self) {
        for running in lock(&self.shared.runs).iter() {
            running.stopped.store(true, Ordering::SeqCst);
        }
    }
}

fn system(agent: &AgentConfig) -> String {
    let AgentConfig { name, permissions, model, .. } = agent;
    let list = |globs: &[String]| match globs {
        [] => "nothing".to_owned(),
        globs => globs.iter().map(|glob| format!("`{glob}`")).collect::<Vec<_>>().join(", "),
    };
    let mut reads = permissions.read.clone();
    reads.extend(permissions.write.iter().cloned());
    let (reads, writes) = (list(&reads), list(&permissions.write));
    let extra = model.as_ref().map_or("", |model| model.instructions.trim());
    format!(
        "You are {name}, an agent in NOMOJI.\n\n{INSTRUCTIONS}\n\n\
        You may read {reads} and change {writes}. The user does not answer while you work, so do \
        what was asked as far as you can, and put questions in the memo.\n\n{extra}"
    )
    .trim()
    .to_owned()
}

/// Why a run ended early.
enum Ended {
    Stopped,
    Failed(String),
}

impl From<ToolError> for Ended {
    fn from(error: ToolError) -> Self {
        Self::Failed(error.to_string())
    }
}

impl Running {
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

impl Shared {
    fn update(&self, running: &Running, change: impl FnOnce(&mut Run)) {
        change(&mut lock(&running.run));
        (self.on_change)();
    }

    /// Uses the vault, unless it has been stopped.
    fn act<T>(&self, running: &Running, action: impl FnOnce(&Toolbox) -> T) -> Result<T, Ended> {
        let _acting = lock(&running.acting);
        if running.stopped() {
            return Err(Ended::Stopped);
        }
        let result = action(&self.toolbox);
        if running.stopped() {
            // Whatever it has just begun.
            let agent = lock(&running.run).agent.clone();
            let _ = self.toolbox.stop(&agent, STOPPED);
            return Err(Ended::Stopped);
        }
        Ok(result)
    }

    fn run(&self, running: &Running, chat: Chat, limit: u64) {
        let state = match self.work(running, chat, limit) {
            Ok(()) => RunState::Done,
            Err(Ended::Stopped) => return,
            Err(Ended::Failed(why)) => {
                let agent = lock(&running.run).agent.clone();
                // If it has a turn.
                if matches!(
                    self.act(running, |toolbox| toolbox.stop(&agent, &why)),
                    Err(Ended::Stopped)
                ) {
                    return;
                }
                RunState::Failed(why)
            }
        };
        self.update(running, |run| {
            if run.state == RunState::Running {
                run.state = state;
            }
        });
    }

    fn work(&self, running: &Running, mut chat: Chat, limit: u64) -> Result<(), Ended> {
        let agent = lock(&running.run).agent.clone();
        let mut reminded = false;
        for _ in 0..MAX_ROUNDS {
            let step = Step::Network { at: Timestamp::now(), host: chat.host().to_owned() };
            self.update(running, |run| run.steps.push(step));
            let reply = chat.ask(&|| running.stopped()).map_err(|error| match error {
                ProviderError::Stopped => Ended::Stopped,
                error => Ended::Failed(error.to_string()),
            })?;
            let mut total = 0;
            self.update(running, |run| {
                run.tokens += reply.tokens;
                total = run.tokens;
                if !reply.text.trim().is_empty() {
                    run.steps.push(Step::Said(reply.text.trim().to_owned()));
                }
            });
            if total > limit {
                return Err(Ended::Failed(format!("It used more than {limit} tokens.")));
            }
            self.act(running, |toolbox| toolbox.spend_tokens(&agent, reply.tokens))??;
            match reply.end {
                End::Done => {}
                End::TooLong => return Err(Ended::Failed("The model ran out of space.".into())),
                End::Refused => return Err(Ended::Failed("The model refused to do this.".into())),
            }
            if reply.calls.is_empty() {
                let has_turn = self.act(running, |toolbox| toolbox.turn_of(&agent))??.is_some();
                if !has_turn {
                    return Ok(());
                }
                if reminded {
                    return Err(Ended::Failed("It did not finish its turn.".into()));
                }
                reminded = true;
                chat.say("Your turn has not ended. Go on, or call complete_turn or abandon_turn.");
                continue;
            }
            let mut answers = Vec::new();
            for call in reply.calls {
                let result = match &call.arguments {
                    Ok(given) => self.call(running, &agent, &call.tool, given)?,
                    Err(error) => Err(ToolError::BadArguments(error.clone())),
                };
                let about = call.arguments.as_ref().ok().and_then(about);
                let error = result.as_ref().err().map(ToString::to_string);
                let turn = result.as_ref().ok().and_then(|value| value["turn"].as_str());
                let turn = turn.filter(|_| is_request(&call.tool)).map(str::to_owned);
                self.update(running, |run| {
                    run.steps.push(Step::Tool { name: call.tool, about, error });
                    run.turn = turn.or(run.turn.take());
                });
                let failed = result.is_err();
                let text = match result {
                    Ok(value) => value.to_string(),
                    Err(error) => {
                        json!({ "error": error.kind(), "message": error.to_string() }).to_string()
                    }
                };
                answers.push(Answer { id: call.id, text, failed });
            }
            chat.answer(answers);
            // Once its turn has ended, however that was, it is done.
            let turn = lock(&running.run).turn.clone();
            if let Some(turn) = turn
                && self.act(running, |toolbox| toolbox.turn_of(&agent))??.is_none()
            {
                let record = self.act(running, |toolbox| toolbox.turn(&turn))??;
                return match record.state {
                    TurnState::Abandoned => Err(Ended::Failed(record.reason.unwrap_or_default())),
                    _ => Ok(()),
                };
            }
        }
        Err(Ended::Failed("It took too many steps.".into()))
    }

    /// Calls a tool. If that has to wait for someone, so does this: asking the model meanwhile
    /// would be a waste.
    fn call(
        &self,
        running: &Running,
        agent: &str,
        tool: &str,
        given: &Value,
    ) -> Result<Result<Value, ToolError>, Ended> {
        let mut result = self.act(running, |toolbox| toolbox.call(agent, tool, given))?;
        // What edit_note says besides.
        let hash = result.as_ref().ok().and_then(|value| value.get("hash").cloned());
        while let Ok(value) = &result
            && let Some(ticket) = value.get("waiting").cloned()
        {
            let given = json!({ "request": ticket });
            result = self.act(running, |toolbox| toolbox.call(agent, "check_request", &given))?;
            if let (Ok(value), Some(hash)) = (&mut result, &hash) {
                value["hash"] = hash.clone();
            }
        }
        Ok(result)
    }
}

fn is_request(tool: &str) -> bool {
    matches!(tool, "request_turn" | "check_request")
}

/// What a call is for, from its arguments.
fn about(given: &Value) -> Option<String> {
    let found = ["path", "query", "folder"].iter().find_map(|name| given[name].as_str());
    found.filter(|text| !text.is_empty()).map(|text| text.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use nomoji_index::Index;
    use nomoji_turn::Session;

    use super::*;
    use crate::provider::tests::stand_in;
    use crate::{Approve, Host, Model, Permissions, Provider};

    struct TestHost(Arc<Mutex<Session>>);

    impl Host for TestHost {
        fn with_session(&self, action: &mut dyn FnMut(&mut Session)) -> Result<(), ToolError> {
            action(&mut lock(&self.0));
            Ok(())
        }

        fn with_index(&self, _: &mut dyn FnMut(&Index)) -> Result<(), ToolError> {
            Err(ToolError::NoVault)
        }
    }

    struct Fixture {
        dir: tempfile::TempDir,
        session: Arc<Mutex<Session>>,
        runs: Runs,
        agent: AgentConfig,
    }

    fn fixture(approve: Approve) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::open(dir.path()).unwrap();
        let agent = AgentConfig {
            id: "a".into(),
            name: "A".into(),
            permissions: Permissions {
                write: vec!["In/**".into()],
                approve,
                ..Permissions::default()
            },
            model: None,
        };
        crate::save(&mut session, std::slice::from_ref(&agent)).unwrap();
        let session = Arc::new(Mutex::new(session));
        let toolbox = Toolbox::new(TestHost(session.clone())).without_patience();
        Fixture { dir, session, runs: Runs::new(Arc::new(toolbox), || {}), agent }
    }

    impl Fixture {
        fn start(&self, replies: Vec<Value>) -> std::sync::mpsc::Receiver<(String, Value)> {
            let replies = replies.into_iter().map(|reply| (200, reply)).collect();
            let (url, sent) = stand_in(replies);
            let model = Model {
                provider: Provider::Compatible { url },
                name: "m".into(),
                instructions: "Be brief.".into(),
            };
            let agent = AgentConfig { model: Some(model), ..self.agent.clone() };
            self.runs.start(&agent, "Write it", None).unwrap();
            sent
        }

        fn until(&self, what: impl Fn(&Run) -> bool) -> Run {
            let started = Instant::now();
            loop {
                let run = self.runs.list().pop().unwrap();
                if what(&run) {
                    return run;
                }
                assert!(started.elapsed() < Duration::from_secs(10), "{run:?}");
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn end(&self) -> Run {
            self.until(|run| run.state != RunState::Running)
        }
    }

    fn says(text: &str, calls: &[(&str, Value)]) -> Value {
        let calls: Vec<_> = calls
            .iter()
            .map(|(name, given)| {
                json!({ "id": *name, "function": { "name": name, "arguments": given.to_string() } })
            })
            .collect();
        json!({
            "choices": [{ "message": { "content": text, "tool_calls": calls } }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 1 },
        })
    }

    fn request() -> (&'static str, Value) {
        ("request_turn", json!({ "scope": ["In/**"], "intent": "Write" }))
    }

    fn create(path: &str) -> (&'static str, Value) {
        ("create_note", json!({ "path": path, "content": "hi\n" }))
    }

    #[test]
    fn an_agent_does_its_work_and_hands_over() {
        let f = fixture(Approve::default());
        let sent = f.start(vec![
            says("Let me see", &[request(), create("Out/x.md")]),
            says("", &[create("In/x.md"), ("complete_turn", json!({ "memo": "Did it" }))]),
        ]);
        let run = f.end();
        assert_eq!((run.state, run.tokens), (RunState::Done, 22));
        let turn = run.turn.unwrap();
        let record = lock(&f.session).turn(&turn).unwrap();
        assert_eq!(record.state, TurnState::Completed);
        assert!(f.dir.path().join("In/x.md").exists() && !f.dir.path().join("Out").exists());
        let [Step::Network { .. }, Step::Said(said), _, Step::Tool { about, error, .. }, ..] =
            &run.steps[..]
        else {
            panic!("{:?}", run.steps)
        };
        assert_eq!((said.as_str(), about.as_deref()), ("Let me see", Some("Out/x.md")));
        assert!(error.is_some());
        let first = sent.recv().unwrap().1["messages"].clone();
        assert!(first[0]["content"].as_str().unwrap().ends_with("Be brief."));
        assert_eq!(first[1]["content"], "Write it");
        let second = sent.recv().unwrap().1["messages"].clone();
        assert!(second[4]["content"].as_str().unwrap().contains("outOfScope"));
    }

    #[test]
    fn it_waits_for_the_user_without_asking_its_model() {
        let f = fixture(Approve { turns: true, ..Approve::default() });
        f.start(vec![
            says("", &[request()]),
            says("", &[create("In/x.md"), ("complete_turn", json!({ "memo": "Did it" }))]),
        ]);
        let started = Instant::now();
        let ticket = loop {
            if let [approval] = &lock(&f.session).approvals()[..] {
                break approval.ticket;
            }
            assert!(started.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(f.runs.list()[0].steps.len(), 1);
        lock(&f.session).approve(ticket, false).unwrap();
        assert_eq!(f.end().state, RunState::Done);
    }

    #[test]
    fn stopping_ends_its_turn_and_what_waits() {
        let f = fixture(Approve::default());
        // After this, its model never answers.
        f.start(vec![says("", &[request(), create("In/x.md")])]);
        let run = f.until(|run| run.steps.len() == 4);
        f.runs.stop(run.id).unwrap();
        assert_eq!(f.end().state, RunState::Stopped);
        assert_eq!(lock(&f.session).turn(&run.turn.unwrap()).unwrap().state, TurnState::Abandoned);

        let f = fixture(Approve { turns: true, ..Approve::default() });
        f.start(vec![says("", &[request()])]);
        while lock(&f.session).approvals().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        f.runs.stop_agent("a").unwrap();
        assert_eq!(f.end().state, RunState::Stopped);
        assert_eq!(lock(&f.session).approvals(), []);
        // It can start again at once.
        f.start(vec![says("Hello", &[])]);
        assert_eq!(f.end().state, RunState::Done);
        assert_eq!(lock(&f.session).approvals(), []);
    }

    #[test]
    fn it_cannot_go_on_for_ever() {
        let mut f = fixture(Approve::default());
        // It leaves its turn open.
        f.start(vec![says("", &[request()]), says("Done!", &[]), says("Really", &[])]);
        let run = f.end();
        assert!(matches!(run.state, RunState::Failed(_)));
        assert_eq!(lock(&f.session).turn(&run.turn.unwrap()).unwrap().state, TurnState::Abandoned);

        // The user ends it, while it waits for them.
        let note = nomoji_turn::VaultPath::new("In/old.md").unwrap();
        lock(&f.session).create_note(&note, "old").unwrap();
        f.start(vec![says("", &[request(), ("delete_note", json!({ "path": "In/old.md" }))])]);
        while lock(&f.session).approvals().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        let turn = f.runs.list().pop().unwrap().turn.unwrap();
        lock(&f.session).abandon_turn(&turn, "No").unwrap();
        assert_eq!(f.end().state, RunState::Failed("No".into()));

        f.agent.permissions.limits.tokens = 10;
        f.start(vec![says("", &[request()])]);
        assert!(matches!(f.end().state, RunState::Failed(why) if why.contains("10 tokens")));
        assert_eq!(lock(&f.session).active_turns().count(), 0);

        let model = f.agent.clone();
        assert!(matches!(f.runs.start(&model, "x", None), Err(RunError::NoModel)));
    }

    #[test]
    fn only_one_at_a_time() {
        let f = fixture(Approve { turns: true, ..Approve::default() });
        f.start(vec![says("", &[request()])]);
        let model = Model {
            provider: Provider::Compatible { url: "http://127.0.0.1:9/v1".into() },
            name: "m".into(),
            instructions: String::new(),
        };
        let agent = AgentConfig { model: Some(model), ..f.agent.clone() };
        while lock(&f.session).approvals().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(f.runs.start(&agent, "x", None), Err(RunError::Busy)));
        assert!(matches!(f.runs.start(&agent, " ", None), Err(RunError::NoIntent)));
    }
}
