//! Temporarily enable the Windows Bluetooth radio only when it was Off.
//! A hidden, nonpersistent Windows PowerShell/WinRT helper owns the original
//! radio state and serializes wake attempts. Its stdin pipe is closed only
//! after the wake transaction has restored its address and notification state,
//! or automatically by the OS if the parent process dies.
use std::{
    io::{BufRead, BufReader},
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::PathBuf,
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::System::{
    SystemInformation::GetSystemDirectoryW, Threading::CREATE_NO_WINDOW,
};

const HELPER: &str = include_str!("windows_radio_power.ps1");
const START_TIMEOUT: Duration = Duration::from_secs(35);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(25);
const EXIT_TIMEOUT: Duration = Duration::from_secs(3);

pub struct RadioPowerSession {
    child: Child,
    input: Option<ChildStdin>,
    events: Receiver<String>,
    temporarily_enabled: bool,
    ready: bool,
    finished: bool,
}

impl RadioPowerSession {
    pub fn start() -> Result<Self, String> {
        // Resolve the real system directory through Windows, never an
        // attacker-influenced PATH or SystemRoot environment override.
        let mut directory = vec![0u16; 32768];
        let length = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), directory.len() as u32) };
        if length == 0 || length as usize >= directory.len() {
            return Err("Windows system directory unavailable".into());
        }
        let root = std::ffi::OsString::from_wide(&directory[..length as usize]);
        let executable = PathBuf::from(root)
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if !executable.is_absolute() || !executable.is_file() {
            return Err("Windows PowerShell is unavailable; Bluetooth was not changed.".into());
        }
        let command = format!("{HELPER}\nexit (Start-Ps5RadioSession)");
        let mut child = Command::new(executable)
            .args(["-NoProfile", "-NonInteractive", "-Command", &command])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Couldn't start the Bluetooth radio helper: {error}"))?;

        let input = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or("Bluetooth radio helper has no output")?;
        let (send, events) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if send.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        let mut session = Self {
            child,
            input,
            events,
            temporarily_enabled: false,
            ready: false,
            finished: false,
        };
        match session.receive(START_TIMEOUT) {
            Ok(message) if message == "READY:On" => session.ready = true,
            Ok(message) if message == "READY:Off" => {
                session.ready = true;
                session.temporarily_enabled = true;
            }
            result => {
                // Never kill the helper on a timeout: closing the pipe lets
                // it restore Off even if the enable call is still finishing.
                drop(session.input.take());
                let _ = session.wait_for_exit(CLEANUP_TIMEOUT);
                session.finished = true;
                return Err(match result {
                    Ok(message) => describe_error(message),
                    Err(error) => error,
                });
            }
        }
        Ok(session)
    }

    pub fn temporarily_enabled(&self) -> bool {
        self.temporarily_enabled
    }

    fn receive(&self, timeout: Duration) -> Result<String, String> {
        self.events
            .recv_timeout(timeout)
            .map_err(|error| format!("Bluetooth radio helper did not confirm its state: {error}"))
    }

    fn wait_for_exit(&mut self, timeout: Duration) -> Result<ExitStatus, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait().map_err(|error| error.to_string())? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(
                    "Bluetooth helper is still completing cleanup; it was not killed.".into(),
                );
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn finish_inner(&mut self) -> Result<(), String> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        drop(self.input.take());
        if !self.ready {
            return self.wait_for_exit(CLEANUP_TIMEOUT).map(|_| ());
        }
        let confirmation = self.receive(CLEANUP_TIMEOUT);
        let exit = self.wait_for_exit(EXIT_TIMEOUT);
        let expected = if self.temporarily_enabled {
            "FINISHED:OFF"
        } else {
            "FINISHED:UNCHANGED"
        };
        let message = confirmation?;
        if message != expected {
            return Err(describe_error(message));
        }
        if !exit?.success() {
            return Err("Bluetooth helper exited unsuccessfully after cleanup.".into());
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.finish_inner()
    }
}

impl Drop for RadioPowerSession {
    fn drop(&mut self) {
        if let Err(error) = self.finish_inner() {
            eprintln!("WARNING: {error}");
        }
    }
}

fn describe_error(message: String) -> String {
    message
        .strip_prefix("ERROR:")
        .map(str::to_owned)
        .unwrap_or_else(|| "Unexpected Bluetooth radio helper response.".to_owned())
}
