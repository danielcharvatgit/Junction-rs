//! Running programs on the host, from inside or outside the Flatpak sandbox.

use std::path::Path;
use std::process::{Command, Stdio};

use super::system::running_under_flatpak;
use crate::log;
use crate::platform::desktop_entry::{self, ExecContext};
use crate::platform::{App, AppAction, Launcher};

/// Whether `program` exists (absolute path or in `$PATH`).
pub fn find_program(program: &str) -> bool {
    let path = Path::new(program);
    if path.is_absolute() {
        return path.is_file();
    }
    // The program may only exist on the host, we can't tell from the sandbox.
    if running_under_flatpak() {
        return true;
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

/// Prefix argv with `flatpak-spawn --host` when sandboxed.
fn host_argv(argv: Vec<String>) -> Vec<String> {
    host_argv_with(argv, running_under_flatpak())
}

fn host_argv_with(argv: Vec<String>, flatpak: bool) -> Vec<String> {
    if flatpak && argv.first().map(String::as_str) != Some("flatpak-spawn") {
        let mut prefixed = vec!["flatpak-spawn".to_owned(), "--host".to_owned()];
        prefixed.extend(argv);
        prefixed
    } else {
        argv
    }
}

fn terminal_argv() -> Vec<String> {
    if let Ok(terminal) = std::env::var("TERMINAL") {
        if !terminal.is_empty() {
            return vec![terminal, "-e".into()];
        }
    }
    for (program, flag) in [
        ("x-terminal-emulator", "-e"),
        ("kgx", "--"),
        ("gnome-terminal", "--"),
        ("konsole", "-e"),
        ("xfce4-terminal", "-x"),
        ("alacritty", "-e"),
        ("foot", ""),
        ("xterm", "-e"),
    ] {
        if find_program(program) {
            let mut argv = vec![program.to_owned()];
            if !flag.is_empty() {
                argv.push(flag.to_owned());
            }
            return argv;
        }
    }
    vec!["xterm".into(), "-e".into()]
}

/// Spawn a detached process. Returns once it has been started.
fn spawn_detached(argv: &[String], working_dir: Option<&Path>) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let (program, args) = argv.split_first().ok_or("Empty command line")?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        // Own process group: not killed along with Junction's terminal.
        .process_group(0);
    if let Some(dir) = working_dir.filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    log::debug(&format!("spawn {argv:?}"));
    let mut child = command
        .spawn()
        .map_err(|err| format!("Could not run {program}: {err}"))?;
    // Reap the child in the background so it doesn't linger as a zombie
    // while Junction keeps running.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Run a command (on the host when sandboxed) and wait for it.
pub fn run_sync(argv: Vec<String>) -> Option<Vec<u8>> {
    let argv = host_argv(argv);
    let (program, args) = argv.split_first()?;
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

/// Launch an application, or one of its actions, with `uri`.
pub fn launch(app: &App, action: Option<&AppAction>, uri: &str) -> Result<(), String> {
    let Launcher::Exec {
        exec,
        desktop_file,
        icon_name,
        terminal,
        working_dir,
    } = &app.launcher
    else {
        return Err("Not an Exec launcher".into());
    };
    let exec = action.map(|a| &a.exec).unwrap_or(exec);
    let ctx = ExecContext {
        uri,
        name: &app.name,
        icon_name: icon_name.as_deref(),
        desktop_file: desktop_file.as_deref(),
    };
    let mut argv = desktop_entry::expand_exec(exec, &ctx)?;
    if *terminal {
        let mut wrapped = terminal_argv();
        wrapped.extend(argv);
        argv = wrapped;
    }
    spawn_detached(&host_argv(argv), working_dir.as_deref())
}

/// Reveal a file in the file manager (FileManager1 D-Bus API, falling back
/// to opening the parent directory).
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    let uri = crate::resource::path_to_file_uri(path);
    let shown = run_sync(vec![
        "gdbus".into(),
        "call".into(),
        "--session".into(),
        "--dest".into(),
        "org.freedesktop.FileManager1".into(),
        "--object-path".into(),
        "/org/freedesktop/FileManager1".into(),
        "--method".into(),
        "org.freedesktop.FileManager1.ShowItems".into(),
        format!("['{}']", uri.replace('\'', "%27")),
        String::new(),
    ]);
    if shown.is_some() {
        return Ok(());
    }
    let parent = path.parent().unwrap_or(path);
    spawn_detached(
        &host_argv(vec![
            "xdg-open".into(),
            crate::resource::path_to_file_uri(parent),
        ]),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_prefix() {
        let argv = vec!["foo".to_owned(), "--bar".to_owned()];
        assert_eq!(host_argv_with(argv.clone(), false), argv);
        assert_eq!(
            host_argv_with(argv.clone(), true),
            ["flatpak-spawn", "--host", "foo", "--bar"]
        );
        let spawn = vec!["flatpak-spawn".to_owned(), "foo".to_owned()];
        assert_eq!(host_argv_with(spawn.clone(), true), spawn);
    }
}
