//! Real policy, but only inside make test-policy's private runtime and D-Bus.
use lm_engine::engine::{spawn, EngineHandle};
use lm_protocol::{AppState, EngineCommand as Cmd, EngineEvent, StripKind};
use serde_json::Value;
use std::{
    fs::File,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};

struct Process(Child);
impl Process {
    fn start(mut cmd: Command) -> Self {
        Self(cmd.spawn().unwrap())
    }
    fn playback(app: &str) -> Self {
        let mut cmd = Command::new("pw-cat");
        let props =
            format!("{{ node.name = {app} application.name = {app} state.restore-target = true }}");
        cmd.args(["--playback", "--raw", "--properties", &props, "-"])
            .stdin(File::open("/dev/zero").unwrap());
        Self::start(cmd)
    }
    fn pulse_player() -> Self {
        let mut cmd = Command::new("pacat");
        cmd.args(["--playback", "--raw", "--client-name=PulseTest"])
            .stdin(File::open("/dev/zero").unwrap());
        Self::start(cmd)
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
const TIMEOUT: Duration = Duration::from_secs(8);
fn until(mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < TIMEOUT, "timed out");
        sleep(Duration::from_millis(60));
    }
}
fn daemon() -> Process {
    let mut cmd = Command::new("pipewire");
    cmd.env("PIPEWIRE_CORE", "lm-test")
        .env_remove("PIPEWIRE_REMOTE");
    let daemon = Process::start(cmd);
    until(|| Command::new("pw-dump").output().unwrap().status.success());
    daemon
}
fn policy() -> Process {
    let mut cmd = Command::new("wireplumber");
    cmd.arg("--profile=policy");
    let wp = Process::start(cmd);
    until(|| {
        String::from_utf8_lossy(
            &Command::new("pw-metadata")
                .args(["-n", "default", "0", "default.audio.sink"])
                .output()
                .unwrap()
                .stdout,
        )
        .contains("default.audio.sink")
    });
    wp
}
fn pulse() -> Process {
    let mut cmd = Command::new("pipewire-pulse");
    cmd.env_remove("PULSE_SERVER");
    let pulse = Process::start(cmd);
    until(|| {
        Command::new("pactl")
            .arg("info")
            .output()
            .unwrap()
            .status
            .success()
    });
    pulse
}
fn send(engine: &EngineHandle, cmd: Cmd) {
    assert!(engine.cmd_tx.send(cmd).is_ok());
}
fn state(engine: &EngineHandle) -> AppState {
    while engine.evt_rx.try_recv().is_ok() {}
    send(engine, Cmd::RequestState);
    loop {
        if let EngineEvent::State(state) = engine.evt_rx.recv_timeout(TIMEOUT).unwrap() {
            return state;
        }
    }
}
fn stop(engine: EngineHandle) {
    send(&engine, Cmd::Shutdown);
    while engine.evt_rx.recv_timeout(TIMEOUT).is_ok() {}
}
fn graph() -> Vec<Value> {
    let out = Command::new("pw-dump").output().unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}
fn manual(app: &str, dest: &str) {
    let objects = graph();
    let stream = objects
        .iter()
        .find(|n| {
            n["info"]["props"]["application.name"] == app
                && n["info"]["props"]["media.class"] == "Stream/Output/Audio"
        })
        .unwrap();
    let sink = objects
        .iter()
        .find(|n| n["info"]["props"]["node.name"] == dest)
        .unwrap();
    assert!(Command::new("pw-metadata")
        .args([
            "-n",
            "default",
            &stream["id"].to_string(),
            "target.object",
            &sink["info"]["props"]["object.serial"].to_string(),
            "Spa:Id"
        ])
        .status()
        .unwrap()
        .success());
}

// Read actual graph links independently of LinuxMeeter's UI, including both
// channels. Once the expected link settles, fail on any subsequent reversal.
fn linked(app: &str, dest: &str) {
    let start = Instant::now();
    let mut stable = None;
    let mut last = vec![];
    loop {
        let g = graph();
        let mut links = vec![];
        for link in g.iter().filter(|n| n["type"] == "PipeWire:Interface:Link") {
            let node = |key: &str| {
                g.iter()
                    .find(|n| n["id"] == link["info"][key])
                    .map(|n| &n["info"]["props"])
            };
            if node("output-node-id").is_some_and(|p| {
                p["application.name"] == app && p["media.class"] == "Stream/Output/Audio"
            }) {
                links.push(
                    node("input-node-id").unwrap()["node.name"]
                        .as_str()
                        .unwrap(),
                );
            }
        }
        if links.len() >= 2 && links.iter().all(|n| *n == dest) {
            let since = stable.get_or_insert_with(Instant::now);
            println!("{app} -> {dest} at {:?}", start.elapsed());
            if since.elapsed() >= Duration::from_millis(1200) {
                return;
            }
        } else {
            assert!(
                stable.is_none() && start.elapsed() < TIMEOUT,
                "{app} expected {dest}, found {links:?}"
            );
            if last != links {
                println!("{app} temporarily on {links:?}");
                last = links.iter().map(|s| s.to_string()).collect();
            }
        }
        sleep(Duration::from_millis(150));
    }
}

#[test]
#[ignore = "run with make test-policy"]
fn policy_moves() {
    assert_eq!(std::env::var("LM_TEST_POLICY").as_deref(), Ok("1"));
    assert_eq!(std::env::var("PIPEWIRE_REMOTE").as_deref(), Ok("lm-test"));
    let pw = daemon();
    let wp = policy();
    let engine = spawn();
    until(|| {
        state(&engine)
            .strips
            .iter()
            .any(|s| s.label == "Music" && s.online)
    });
    let strips = state(&engine).strips;
    let strip = |name: &str| strips.iter().find(|s| s.label == name).unwrap();
    let (system, music, chat) = (strip("System"), strip("Music"), strip("Chat"));
    send(&engine, Cmd::SetDefaultOutput { on: true });
    let app = "TestClips";
    let assign = |e: &EngineHandle, name: &str, strip| {
        send(
            e,
            Cmd::SetAppStrip {
                profile: state(e).profile_name,
                app: name.into(),
                strip,
            },
        )
    };
    let profile = |name: &str| Cmd::LoadProfile { name: name.into() };
    let copy = |name: &str| Cmd::SaveProfileAs { name: name.into() };
    let first = Process::playback(app);
    linked(app, &system.node_base());
    assign(&engine, app, Some(music.id));
    linked(app, &music.node_base());
    let duplicate = Process::playback(app);
    until(|| {
        state(&engine)
            .apps
            .iter()
            .any(|a| a.name == app && a.streams == 2 && a.on_strip == 2 && a.targets == ["Music"])
    });
    drop(duplicate);
    until(|| {
        state(&engine)
            .apps
            .iter()
            .any(|a| a.name == app && a.streams == 1)
    });
    send(&engine, copy("Control"));
    assign(&engine, app, None);
    linked(app, &system.node_base());
    // Seed a real competing remembered destination, then prove it takes
    // effect on reopening the exact same stream with no LinuxMeeter rule.
    manual(app, &chat.node_base());
    linked(app, &chat.node_base());
    drop(first);
    let control = Process::playback(app);
    linked(app, &chat.node_base());
    drop(control);
    send(&engine, profile("Default"));
    until(|| state(&engine).profile_name == "Default");
    let second = Process::playback(app);
    linked(app, &music.node_base());
    manual(app, &chat.node_base());
    linked(app, &chat.node_base());
    until(|| {
        state(&engine)
            .apps
            .iter()
            .any(|a| a.name == app && a.targets == ["Chat"] && a.on_strip == 0)
    });
    assign(&engine, app, Some(music.id));
    linked(app, &music.node_base());
    send(&engine, copy("Other"));
    assign(&engine, app, Some(chat.id));
    linked(app, &chat.node_base());
    send(&engine, profile("Default"));
    linked(app, &music.node_base());
    send(&engine, profile("Other"));
    linked(app, &chat.node_base());
    send(&engine, profile("Control"));
    linked(app, &system.node_base());
    drop(second);
    let third = Process::playback(app);
    linked(app, &system.node_base());
    send(&engine, profile("Default"));
    linked(app, &music.node_base());
    println!("Restart mixer");
    stop(engine);
    let engine = spawn();
    linked(app, &music.node_base());
    manual(app, &chat.node_base());
    linked(app, &chat.node_base());
    println!("Restart WirePlumber");
    drop(wp);
    let wp = policy();
    linked(app, &music.node_base());
    let server = pulse();
    let player = Process::pulse_player();
    linked("PulseTest", &system.node_base());
    assign(&engine, "PulseTest", Some(music.id));
    linked("PulseTest", &music.node_base());
    println!("Restart pipewire-pulse");
    drop(server);
    drop(player);
    let server = pulse();
    let player = Process::pulse_player();
    linked("PulseTest", &music.node_base());
    drop(player);
    drop(server);
    let other = Process::playback("Unmanaged");
    linked("Unmanaged", &system.node_base());
    manual("Unmanaged", &chat.node_base());
    linked("Unmanaged", &chat.node_base());
    drop(other);
    drop(third);
    drop(wp);
    println!("Restart PipeWire");
    drop(pw);
    sleep(Duration::from_millis(500));
    let _pw = daemon();
    let _wp = policy();
    until(|| {
        state(&engine)
            .strips
            .iter()
            .any(|s| s.label == "Music" && s.online)
    });
    println!("Reopen after the 60s transient restore deadline");
    sleep(Duration::from_secs(61));
    println!("After expiry, saved rules still apply");
    let _late = Process::playback(app);
    linked(app, &music.node_base());
    send(&engine, copy("Missing"));
    send(
        &engine,
        Cmd::SetAppStrip {
            profile: "Default".into(),
            app: app.into(),
            strip: None,
        },
    );
    assert!(state(&engine)
        .apps
        .iter()
        .any(|a| a.name == app && a.strip == Some(music.id)));
    send(&engine, Cmd::RemoveStrip { strip: music.id });
    send(
        &engine,
        Cmd::AddStrip {
            kind: StripKind::Virtual,
            hw_key: None,
        },
    );
    until(|| {
        let s = state(&engine);
        s.strips.len() == strips.len()
            && !s.strips.iter().any(|s| s.id == music.id)
            && s.apps
                .iter()
                .any(|a| a.name == app && a.strip == Some(music.id))
    });
    send(&engine, profile("Default"));
    linked(app, &music.node_base());
    stop(engine);
}
