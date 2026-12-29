//! The older protocol for files, secured from the first byte on: commands on one connection, and another one for each file.

use std::path::Path;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

use super::{Fault, Secured};

/// The port on which a server expects a secured connection at once.
const PORT: u16 = 990;
const SILENCE: Duration = Duration::from_secs(60);
const LONGEST_LINE: u64 = 8 << 10;
const LONGEST_LIST: u64 = 16 << 20;

struct Reply {
    code: u16,
    text: String,
}

pub struct Ftps<'a> {
    secured: &'a Secured,
    host: String,
    commands: BufReader<TlsStream<TcpStream>>,
}

impl<'a> Ftps<'a> {
    pub async fn sign_in(secured: &'a Secured, host: &str, user: &str, password: &str) -> Result<Self, Fault> {
        let commands = BufReader::new(secured.connect(host, PORT).await?);
        let mut out = Self { secured, host: host.to_string(), commands };
        out.expect(&[220]).await?;
        out.send("USER", user).await?;
        let mut reply = out.reply().await?;
        if reply.code == 331 {
            out.send("PASS", password).await?;
            reply = out.reply().await?;
        }
        match reply.code {
            230 => {}
            // the server gives one number for a wrong password and for too many sessions
            530 => return Err(Fault::Refused { why: reply.text, is_wrong: false }),
            _ => return Err(out.unexpected(&reply)),
        }
        // the connections of the files are secured too, and nothing in a file is changed on its way
        for (command, value) in [("PBSZ", "0"), ("PROT", "P"), ("TYPE", "I")] {
            out.send(command, value).await?;
            out.expect(&[200]).await?;
        }
        Ok(out)
    }

    /// The names in a folder. One that is not there has none.
    pub async fn list(&mut self, folder: &str) -> Result<Vec<String>, Fault> {
        let mut bytes = Vec::new();
        match self.transfer("NLST", folder, LONGEST_LIST, &mut bytes).await {
            Ok(()) => {}
            Err(Fault::NotThere(_)) => return Ok(Vec::new()),
            Err(problem) => return Err(problem),
        }
        let text = String::from_utf8_lossy(&bytes);
        // some servers write the folder before each name
        let name = |line: &str| line.trim().rsplit(['/', '\\']).next().unwrap_or_default().to_string();
        Ok(text.lines().map(name).filter(|n| !n.is_empty()).collect())
    }

    pub async fn fetch(&mut self, path: &str, to: &Path) -> Result<(), Fault> {
        let writing = |e| Fault::broken("it cannot be written", e);
        let mut file = tokio::fs::File::create(to).await.map_err(writing)?;
        self.transfer("RETR", path, super::LARGEST, &mut file).await?;
        file.flush().await.map_err(writing)
    }

    pub async fn sign_out(mut self) {
        // the server ends the session by itself soon after
        let _ = self.send("QUIT", "").await;
    }

    async fn transfer(
        &mut self,
        command: &str,
        path: &str,
        largest: u64,
        to: &mut (impl AsyncWriteExt + Unpin),
    ) -> Result<(), Fault> {
        self.send("EPSV", "").await?;
        let reply = self.expect(&[229]).await?;
        let port = port(&reply.text).ok_or_else(|| self.unexpected(&reply))?;
        let plain = self.secured.plain(&self.host, port).await?;
        self.send(command, path).await?;
        let reply = self.reply().await?;
        match reply.code {
            125 | 150 => {}
            450 | 550 => return Err(Fault::NotThere(format!("the server says {}", reply.code))),
            _ => return Err(self.unexpected(&reply)),
        }
        let mut data = self.secured.over(&self.host, plain).await?;
        let mut part = vec![0; 64 << 10];
        let mut size = 0;
        loop {
            let read = match tokio::time::timeout(SILENCE, data.read(&mut part)).await {
                Ok(Ok(0)) => break,
                Ok(Ok(read)) => read,
                // some servers close without the last word. Whether everything was sent, the reply below says.
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Ok(Err(e)) => return Err(Fault::broken(&self.host, format!("it broke off: {e}"))),
                Err(_) => return Err(Fault::broken(&self.host, "it broke off: nothing came for a minute")),
            };
            size += read as u64;
            if size > largest {
                return Err(Fault::broken(&self.host, "it is far too large"));
            }
            to.write_all(&part[..read]).await.map_err(|e| Fault::broken("it cannot be written", e))?;
        }
        drop(data);
        self.expect(&[226, 250]).await?;
        Ok(())
    }

    async fn send(&mut self, command: &str, value: &str) -> Result<(), Fault> {
        // a line break in a value would be a second command
        if value.contains(['\r', '\n']) {
            return Err(Fault::broken(&self.host, "a name or password has a line break in it"));
        }
        let line = if value.is_empty() { format!("{command}\r\n") } else { format!("{command} {value}\r\n") };
        let sending = async {
            self.commands.write_all(line.as_bytes()).await?;
            self.commands.flush().await
        };
        match tokio::time::timeout(SILENCE, sending).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(Fault::broken(&self.host, e)),
            Err(_) => Err(Fault::broken(&self.host, "it does not answer")),
        }
    }

    /// One reply, which can have several lines. The last one begins with the number and a space.
    async fn reply(&mut self) -> Result<Reply, Fault> {
        let mut size = 0;
        loop {
            let mut line = Vec::new();
            let mut limited = (&mut self.commands).take(LONGEST_LINE);
            let read = match tokio::time::timeout(SILENCE, limited.read_until(b'\n', &mut line)).await {
                Ok(Ok(0)) => return Err(Fault::broken(&self.host, "it closed the connection")),
                Ok(Ok(read)) => read,
                Ok(Err(e)) => return Err(Fault::broken(&self.host, e)),
                Err(_) => return Err(Fault::broken(&self.host, "it does not answer")),
            };
            size += read as u64;
            if size > 16 * LONGEST_LINE {
                return Err(Fault::broken(&self.host, "its answer makes no sense"));
            }
            let line = String::from_utf8_lossy(&line);
            if let Some((code, text)) = line.trim_end().split_at_checked(3)
                && let Ok(code) = code.parse()
                && (text.is_empty() || text.starts_with(' '))
            {
                return Ok(Reply { code, text: text.trim().to_string() });
            }
        }
    }

    async fn expect(&mut self, codes: &[u16]) -> Result<Reply, Fault> {
        let reply = self.reply().await?;
        if codes.contains(&reply.code) { Ok(reply) } else { Err(self.unexpected(&reply)) }
    }

    fn unexpected(&self, reply: &Reply) -> Fault {
        Fault::broken(&self.host, format!("the server says {} {}", reply.code, reply.text))
    }
}

/// From `Entering Extended Passive Mode (|||50001|)`.
fn port(text: &str) -> Option<u16> {
    text.split_once("(|||")?.1.split_once('|')?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_of_the_next_file_is_read_from_the_reply() {
        assert_eq!(port("Entering Extended Passive Mode (|||50001|)"), Some(50001));
        assert_eq!(port("Entering Passive Mode (192,0,2,1,195,81)"), None);
    }
}
