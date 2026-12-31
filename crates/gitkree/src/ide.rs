//! `IntelliJ` IDEA: how the app finds it, and opens a file in it.

use std::env;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::thread;

use gitkree_exit::OrError as _;
use gitkree_exit::OrNone as _;

pub(crate) const NAME: &str = "IntelliJ IDEA";

/// The entry that `IntelliJ` IDEA writes in the menu of the applications, in the home folder.
const ENTRY: &str = ".local/share/applications/jetbrains-idea.desktop";

#[derive(Debug, thiserror::Error)]
pub(crate) enum OpenError {
    #[error("the file is not on the disk")]
    NoFile,
    #[error("cannot start {NAME}: {0}")]
    Start(io::Error),
}

/// The IDE of this computer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ide {
    program: PathBuf,
}

impl Ide {
    /// None when the IDE has no entry in the menu of the applications.
    pub(crate) fn find() -> Option<Self> {
        let entry = env::home_dir().or_none()?.join(ENTRY);
        let text = fs::read_to_string(entry).ok().or_none()?;
        return Self::parse(&text);
    }

    /// Opens a file, without waiting for the IDE.
    pub(crate) fn open(
        &self,
        file: &Path,
        line: Option<LineNumber>,
    ) -> Result<(), OpenError> {
        // For a path that does not exist, the IDE shows an empty file
        if !file.is_file() {
            return Err(OpenError::NoFile);
        }
        let mut command = self.command(file, line);
        // Its own group: a Ctrl+C in the terminal of the app does not stop the IDE
        let mut started = command.process_group(0).spawn().map_err(OpenError::Start).or_error()?;
        // Without a wait, the process stays in the list of the system after its end
        let waiting = thread::Builder::new()
            .name("gitkree-ide".to_owned())
            .spawn(move || return started.wait());
        drop(waiting);
        return Ok(());
    }

    fn command(
        &self,
        file: &Path,
        line: Option<LineNumber>,
    ) -> Command {
        let mut command = Command::new(&self.program);
        match line {
            None => {}
            Some(LineNumber(number)) => {
                command.args(["--line", &number.to_string()]);
            }
        }
        command
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        return command;
    }

    /// Reads the program in the text of a desktop entry.
    fn parse(entry: &str) -> Option<Self> {
        let exec = entry
            .lines()
            .find_map(|line| return line.strip_prefix("Exec="))
            .or_none()?;
        // A path with a space has quotes, and "%f" is the place of the file
        let program = exec.strip_prefix('"').map_or_else(
            || return exec.split(' ').next(),
            |quoted| return quoted.split('"').next(),
        );
        return program.filter(|path| return Path::new(path).is_absolute()).map(|path| {
            return Self {
                program: PathBuf::from(path),
            };
        });
    }
}

/// The number of a line in a file: the first one is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LineNumber(u32);

impl LineNumber {
    /// None for 0: no line has this number.
    pub(crate) const fn parse(number: u32) -> Option<Self> {
        if number == 0 {
            return None;
        }
        return Some(Self(number));
    }
}

impl Display for LineNumber {
    fn fmt(
        &self,
        f: &mut Formatter<'_>,
    ) -> fmt::Result {
        return self.0.fmt(f);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::ffi::OsStr;
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::Duration;
    use std::time::Instant;

    use super::*;

    /// An IDE that writes its arguments in the file `opened` of a folder.
    pub(crate) fn fake(folder: &Path) -> Ide {
        let program = folder.join("idea");
        let text = format!(
            "#!/bin/sh\necho \"$@\" > '{0}/part'\nmv '{0}/part' '{0}/opened'\n",
            folder.display()
        );
        fs::write(&program, text).unwrap();
        fs::set_permissions(
            &program,
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        return Ide { program };
    }

    /// The arguments that the fake IDE got.
    pub(crate) fn opened(folder: &Path) -> String {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            match fs::read_to_string(folder.join("opened")) {
                Err(_) => thread::sleep(Duration::from_millis(5)),
                Ok(text) => return text,
            }
        }
        panic!("the IDE did not start");
    }

    #[test]
    fn open_gives_the_line_and_the_file_to_the_ide() {
        let folder = tempfile::tempdir().unwrap();
        let ide = fake(folder.path());
        let file = folder.path().join("cart.rs");
        fs::write(&file, "").unwrap();
        ide.open(&file, LineNumber::parse(42)).unwrap();
        assert_eq!(
            opened(folder.path()),
            format!("--line 42 {}\n", file.display())
        );
        let command = ide.command(&file, None);
        assert_eq!(
            command.get_args().collect::<Vec<&OsStr>>(),
            [file.as_os_str()]
        );
    }

    #[test]
    fn open_refuses_a_file_that_is_not_there_and_tells_when_the_ide_does_not_start() {
        let folder = tempfile::tempdir().unwrap();
        let ide = Ide {
            program: folder.path().join("missing"),
        };
        let file = folder.path().join("cart.rs");
        assert!(matches!(
            ide.open(&file, None),
            Err(OpenError::NoFile)
        ));
        // A submodule is a folder: the IDE opens it as a project
        assert!(matches!(
            ide.open(folder.path(), None),
            Err(OpenError::NoFile)
        ));
        fs::write(&file, "").unwrap();
        assert!(matches!(
            ide.open(&file, None),
            Err(OpenError::Start(_))
        ));
    }

    #[test]
    fn parse_reads_the_program_with_or_without_quotes() {
        for (exec, program) in [
            (
                "Exec=\"/my apps/bin/idea\" %f",
                Some("/my apps/bin/idea"),
            ),
            (
                "Exec=/opt/idea/bin/idea %f",
                Some("/opt/idea/bin/idea"),
            ),
            ("Exec=idea %f", None),
            ("Exec=", None),
            ("Name=IntelliJ IDEA", None),
        ] {
            let ide = Ide::parse(&format!(
                "[Desktop Entry]\nType=Application\n{exec}\n"
            ));
            let found = ide.map(|found| return found.program);
            assert_eq!(
                found,
                program.map(PathBuf::from),
                "{exec}"
            );
        }
    }
}
