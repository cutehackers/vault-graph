use std::cell::RefCell;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct BatchProcess {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

pub(crate) struct BlobReader {
    dir: PathBuf,
    process: RefCell<Option<BatchProcess>>,
}

fn start_batch(dir: &Path) -> io::Result<BatchProcess> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipes = child.stdin.take().zip(child.stdout.take());
    let Some((input, output)) = pipes else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::Error::from(io::ErrorKind::BrokenPipe));
    };
    Ok(BatchProcess {
        child,
        input,
        output: BufReader::new(output),
    })
}

fn read_answer(process: &mut BatchProcess, object: &str) -> io::Result<Option<Vec<u8>>> {
    writeln!(process.input, "{object}")?;
    process.input.flush()?;
    let mut head = String::new();
    if process.output.read_line(&mut head)? == 0 {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
    }
    let mut fields = head.trim_end().rsplitn(3, ' ');
    let size = fields.next().and_then(|size| size.parse::<usize>().ok());
    let kind = fields.next();
    let (Some(size), Some(kind), Some(_)) = (size, kind, fields.next()) else {
        return Ok(None);
    };
    let mut content = vec![0; size + 1];
    process.output.read_exact(&mut content)?;
    content.truncate(size);
    Ok((kind == "blob").then_some(content))
}

impl BlobReader {
    pub(crate) fn open(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            process: RefCell::new(None),
        }
    }

    pub(crate) fn read_object(&self, object: &str) -> io::Result<Vec<u8>> {
        if object.contains('\n') {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        let mut slot = self.process.borrow_mut();
        let process = match slot.as_mut() {
            Some(process) => process,
            None => slot.insert(start_batch(&self.dir)?),
        };
        match read_answer(process, object) {
            Ok(Some(content)) => Ok(content),
            Ok(None) => Err(io::Error::from(io::ErrorKind::NotFound)),
            Err(error) => {
                if let Some(mut broken) = slot.take() {
                    let _ = broken.child.kill();
                    let _ = broken.child.wait();
                }
                Err(error)
            }
        }
    }
}

impl Drop for BlobReader {
    fn drop(&mut self) {
        if let Some(process) = self.process.get_mut().take() {
            let BatchProcess {
                mut child, input, ..
            } = process;
            drop(input);
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use super::BlobReader;

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("git runs");
        assert!(status.status.success(), "git {args:?}");
    }

    fn make_repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a temporary folder");
        git(dir.path(), &["init", "-q", "-b", "main"]);
        git(dir.path(), &["config", "user.email", "t@example.com"]);
        git(dir.path(), &["config", "user.name", "t"]);
        std::fs::create_dir_all(dir.path().join("app/src")).unwrap();
        std::fs::write(dir.path().join("app/src/a.rs"), "fn a() {}\n").unwrap();
        std::fs::write(dir.path().join("app/src/b.bin"), [0_u8, 159, 146, 150, 10]).unwrap();
        std::fs::write(dir.path().join("app/src/empty.rs"), "").unwrap();
        git(dir.path(), &["add", "-A"]);
        git(dir.path(), &["commit", "-qm", "first"]);
        dir
    }

    #[test]
    fn one_reader_reads_several_files_of_a_commit_with_their_exact_bytes() {
        let dir = make_repository();
        let reader = BlobReader::open(&dir.path().join("app"));
        assert_eq!(
            reader.read_object("HEAD:./src/a.rs").unwrap(),
            b"fn a() {}\n"
        );
        assert_eq!(
            reader.read_object("HEAD:./src/b.bin").unwrap(),
            [0_u8, 159, 146, 150, 10]
        );
        assert_eq!(reader.read_object("HEAD:./src/empty.rs").unwrap(), b"");
        assert_eq!(
            reader.read_object("HEAD:./src/a.rs").unwrap(),
            b"fn a() {}\n"
        );
    }

    #[test]
    fn a_missing_file_a_folder_and_a_name_with_a_line_break_are_not_found_and_the_next_read_works()
    {
        let dir = make_repository();
        let reader = BlobReader::open(dir.path());
        for object in [
            "HEAD:./app/none.rs",
            "HEAD:./app/src",
            "nope:./x",
            "HEAD:./a\nb",
        ] {
            let error = reader.read_object(object).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::NotFound, "{object}");
        }
        assert_eq!(
            reader.read_object("HEAD:./app/src/a.rs").unwrap(),
            b"fn a() {}\n"
        );
    }

    #[test]
    fn a_folder_that_is_no_repository_gives_an_error_and_no_panic() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        let reader = BlobReader::open(dir.path());
        assert!(reader.read_object("HEAD:./a.rs").is_err());
        assert!(reader.read_object("HEAD:./a.rs").is_err());
    }
}
