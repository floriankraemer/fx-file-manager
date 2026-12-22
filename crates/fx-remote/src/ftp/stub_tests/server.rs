//! A loopback FTP server holding its files in memory, with switchable extensions and refusals.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(super) struct Fake {
    pub files: Mutex<BTreeMap<String, Vec<u8>>>,
    /// Every command line received, on any connection.
    pub seen: Mutex<Vec<String>>,
    /// Lines of the FEAT answer.
    pub features: &'static [&'static str],
    /// Commands starting with the first text are answered with the second instead.
    pub refuse: &'static [(&'static str, &'static str)],
}

impl Fake {
    pub fn count(&self, verb: &str) -> usize {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|line| line.starts_with(verb)).count()
    }

    pub fn names(&self) -> Vec<String> {
        self.files.lock().unwrap().keys().cloned().collect()
    }

    pub fn add(&self, path: &str, data: &[u8]) {
        let mut files = self.files.lock().unwrap();
        files.insert(path.to_owned(), data.to_vec());
    }

    fn size(&self, path: &str) -> Option<usize> {
        self.files.lock().unwrap().get(path).map(Vec::len)
    }

    /// One line per file directly inside `dir`.
    fn lines(&self, dir: &str, line: impl Fn(&str, usize) -> String) -> String {
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        let files = self.files.lock().unwrap();
        files
            .iter()
            .filter_map(|(path, data)| Some((path.strip_prefix(&prefix)?, data.len())))
            .filter(|(name, _)| !name.contains('/'))
            .map(|(name, size)| line(name, size) + "\r\n")
            .collect()
    }
}

struct Session {
    fake: Arc<Fake>,
    out: TcpStream,
    passive: Option<TcpListener>,
    renaming: String,
}

impl Session {
    fn say(&mut self, reply: &str) -> std::io::Result<()> {
        self.out.write_all(format!("{reply}\r\n").as_bytes())
    }

    fn open_passive(&mut self) -> std::io::Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        self.passive = Some(listener);
        self.say(&format!("227 ok (127,0,0,1,{},{})", port / 256, port % 256))
    }

    /// Runs one transfer over the data connection announced by the last PASV.
    fn transfer(
        &mut self,
        run: impl FnOnce(&mut TcpStream) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let listener = self
            .passive
            .take()
            .ok_or(std::io::ErrorKind::NotConnected)?;
        self.say("150 opening")?;
        let (mut data, _) = listener.accept()?;
        run(&mut data)?;
        drop(data);
        self.say("226 done")
    }

    fn send_listing(&mut self, text: String) -> std::io::Result<()> {
        self.transfer(|data| data.write_all(text.as_bytes()))
    }

    fn store(&mut self, path: &str) -> std::io::Result<()> {
        let fake = Arc::clone(&self.fake);
        self.transfer(|data| {
            let mut body = Vec::new();
            data.read_to_end(&mut body)?;
            fake.add(path, &body);
            Ok(())
        })
    }

    fn features(&mut self) -> std::io::Result<()> {
        let lines: String = self
            .fake
            .features
            .iter()
            .map(|feature| format!(" {feature}\r\n"))
            .collect();
        self.say(&format!("211-Features\r\n{lines}211 End"))
    }

    fn stat(&mut self, path: &str) -> std::io::Result<()> {
        match self.fake.size(path) {
            Some(size) => self.say(&format!(
                "250-Listing\r\n type=file;size={size}; {path}\r\n250 End"
            )),
            None => self.say("550 No such file"),
        }
    }

    fn delete(&mut self, path: &str) -> std::io::Result<()> {
        let removed = self.fake.files.lock().unwrap().remove(path);
        match removed {
            Some(_) => self.say("250 deleted"),
            None => self.say("550 No such file"),
        }
    }

    fn rename_to(&mut self, path: &str) -> std::io::Result<()> {
        let mut files = self.fake.files.lock().unwrap();
        let data = files.remove(&self.renaming).unwrap_or_default();
        files.insert(path.to_owned(), data);
        drop(files);
        self.say("250 renamed")
    }

    fn handle(&mut self, verb: &str, arg: &str) -> std::io::Result<()> {
        match verb {
            "USER" => self.say("331 password please"),
            "PASS" => self.say("230 in"),
            "TYPE" | "NOOP" => self.say("200 ok"),
            "PWD" => self.say("257 \"/\""),
            "FEAT" => self.features(),
            "PASV" => self.open_passive(),
            "LIST" => {
                let text = self.fake.lines(arg, |name, size| {
                    format!("-rw-r--r-- 1 u g {size} Jan  2  2020 {name}")
                });
                self.send_listing(text)
            }
            "MLSD" => {
                let text = self
                    .fake
                    .lines(arg, |name, size| format!("type=file;size={size}; {name}"));
                self.send_listing(text)
            }
            "MLST" => self.stat(arg),
            "STOR" => self.store(arg),
            "DELE" => self.delete(arg),
            "RNFR" => {
                self.renaming = arg.to_owned();
                self.say("350 ready")
            }
            "RNTO" => self.rename_to(arg),
            "ABOR" => self.say("226 aborted"),
            _ => self.say("502 not implemented"),
        }
    }

    fn serve(mut self) -> std::io::Result<()> {
        let commands = BufReader::new(self.out.try_clone()?);
        self.say("220 hello")?;
        for line in commands.lines() {
            let line = line?;
            self.fake.seen.lock().unwrap().push(line.clone());
            let refused = self.fake.refuse.iter().find(|(c, _)| line.starts_with(c));
            if let Some((_, reply)) = refused {
                self.say(reply)?;
                continue;
            }
            let (verb, arg) = line.split_once(' ').unwrap_or((&line, ""));
            self.handle(verb, arg)?;
        }
        Ok(())
    }
}

/// Serves `fake` on a loopback port, one thread per control connection.
pub(super) fn start(fake: &Arc<Fake>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let fake = Arc::clone(fake);
    std::thread::spawn(move || {
        for out in listener.incoming().flatten() {
            let session = Session {
                fake: Arc::clone(&fake),
                out,
                passive: None,
                renaming: String::new(),
            };
            std::thread::spawn(move || session.serve());
        }
    });
    port
}
