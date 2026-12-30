use crate::model::Session;
use anyhow::Result;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub struct Mobile {
    pub url: String,
    pub port: u16,
    stop: Arc<AtomicBool>,
    body: Arc<Mutex<String>>,
}
impl Mobile {
    pub fn start() -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let mut random = [0u8; 24];
        getrandom::fill(&mut random)?;
        let path: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let state = Self {
            url: format!("http://127.0.0.1:{port}/{path}"),
            port,
            stop: Arc::default(),
            body: Arc::default(),
        };
        let stop = state.stop.clone();
        let body = state.body.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let _ = respond(stream, &path, &body);
            }
        });
        Ok(state)
    }
    pub fn update(&self, sessions: &[Session]) {
        let mut rows: Vec<_> = sessions.iter().filter(|s| s.status().is_some()).collect();
        rows.sort_by_key(|s| {
            (
                !s.attention(),
                s.active().is_none(),
                std::cmp::Reverse(s.updated),
            )
        });
        // Never serialize titles, role names, paths, prompts, logs or approvals.
        let mut page = String::from(
            "<!doctype html><html lang={lang}><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><meta http-equiv=refresh content=10><title>NyxOS</title><style>body{font:16px system-ui;color:#eee;background:#181820;margin:1.2rem}p{padding:1rem 0;border-bottom:1px solid #454551}b{color:#baa2ff}</style><h2>NyxOS · {status}</h2>",
        ).replace("{lang}", t!("en", "vi")).replace("{status}", t!("Status", "Trạng thái"));
        for s in rows.into_iter().take(40) {
            let label = if s.paused {
                t!("Paused", "Đã tạm dừng")
            } else {
                s.status_label(t!("Ready", "Sẵn sàng"))
            };
            page.push_str(&tf!(
                "<p><b>#{}</b>　{} · {} queued</p>",
                "<p><b>#{}</b>　{} · {} chờ</p>",
                s.id,
                label,
                s.queued()
            ));
        }
        *self.body.lock().unwrap() = page;
    }
}
impl Drop for Mobile {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(
            &([127, 0, 0, 1], self.port).into(),
            Duration::from_millis(30),
        );
    }
}
fn respond(mut stream: TcpStream, path: &str, body: &Mutex<String>) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut buf = [0; 1024];
    let mut len = 0;
    while len < buf.len() {
        let n = stream.read(&mut buf[len..])?;
        if n == 0 {
            break;
        }
        len += n;
        if buf[..len].contains(&b'\n') {
            break;
        }
    }
    let (status, page) = if buf[..len].starts_with(format!("GET /{path} HTTP/1.").as_bytes()) {
        ("200 OK", body.lock().unwrap().clone())
    } else {
        ("404 Not Found", String::new())
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )?;
    Ok(())
}
