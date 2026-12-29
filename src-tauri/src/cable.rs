//! Turns the VB-Audio Virtual Cable device on while NBox runs and off when it closes.
//!
//! Enabling/disabling a device needs admin rights. Rather than a UAC prompt on every
//! open and close, a one-time elevated setup (scripts/cable-tasks.ps1) registers two scheduled
//! tasks that switch the device as SYSTEM and that the normal user is allowed to start.
//! NBox then just runs `schtasks /run`, with no prompt.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HWID: &str = "VBAudioVACWDM";
const TASK_ON: &str = r"\NBox\CableOn";
const TASK_OFF: &str = r"\NBox\CableOff";
const SETUP_SCRIPT: &str = include_str!("../scripts/cable-tasks.ps1");

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CableInfo {
    /// VB-Cable driver is installed.
    pub installed: bool,
    /// One-time setup done: NBox can switch the cable on/off by itself.
    pub auto_control: bool,
}

fn run_hidden(program: &str, args: &[&str]) -> Option<std::process::Output> {
    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .ok()
}

fn schtasks_ok(args: &[&str]) -> bool {
    run_hidden("schtasks", args).map(|o| o.status.success()).unwrap_or(false)
}

pub fn info() -> CableInfo {
    let installed = is_installed();
    CableInfo {
        installed,
        auto_control: installed && schtasks_ok(&["/query", "/tn", TASK_ON]) && schtasks_ok(&["/query", "/tn", TASK_OFF]),
    }
}

/// Looks for the hardware id in `pnputil /enum-devices` (works without admin).
///
/// The "Status" line is deliberately not used to tell whether the cable is on: it is translated,
/// and some Windows builds print "Disconnected" for a disabled device. Callers check whether the
/// audio device is visible instead (`engine::has_cable`).
fn is_installed() -> bool {
    run_hidden("pnputil", &["/enum-devices", "/deviceid", HWID, "/deviceids"])
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).contains(HWID))
}

pub fn turn_on() -> bool {
    schtasks_ok(&["/run", "/tn", TASK_ON])
}

pub fn turn_off() -> bool {
    schtasks_ok(&["/run", "/tn", TASK_OFF])
}

/// Polls until `ready()` is true or the timeout passes.
pub fn wait_until(timeout: Duration, mut ready: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if ready() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    ready()
}

/// Runs the one-time setup elevated. Shows exactly one UAC prompt.
pub fn run_setup(work_dir: &Path) -> Result<(), String> {
    let script = work_dir.join("cable_setup.ps1");
    std::fs::write(&script, SETUP_SCRIPT).map_err(|e| format!("Couldn't write setup script: {e}"))?;
    let launcher = format!(
        "try {{ $p = Start-Process powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden \
         -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','\"{}\"'; exit $p.ExitCode }} catch {{ exit 1223 }}",
        script.display()
    );
    let out = run_hidden("powershell", &["-NoProfile", "-WindowStyle", "Hidden", "-Command", &launcher])
        .ok_or("Couldn't start PowerShell")?;
    let _ = std::fs::remove_file(&script);
    match out.status.code() {
        Some(0) if info().auto_control => Ok(()),
        Some(1223) => Err("Setup cancelled (the admin prompt was declined).".into()),
        _ => Err("Setup failed: NBox couldn't register the cable on/off tasks.".into()),
    }
}
