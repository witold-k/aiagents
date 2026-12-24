// SPDX-License-Identifier: Apache-2.0

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn error(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            body: serde_json::json!({"error": message.into()})
                .to_string()
                .into_bytes(),
        }
    }
}

pub struct Provider {
    address: SocketAddr,
    stopped: Arc<AtomicBool>,
    requests: Arc<AtomicUsize>,
    worker: Option<JoinHandle<()>>,
}

impl Provider {
    pub fn start(mut handle: impl FnMut(Request) -> Response + Send + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let stopped = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicUsize::new(0));
        let worker = {
            let stopped = stopped.clone();
            let requests = requests.clone();
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stopped.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(mut stream) = stream {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
                        let reply = match read_request(&stream) {
                            Ok(request) => {
                                requests.fetch_add(1, Ordering::Relaxed);
                                handle(request)
                            }
                            Err(error) => Response::error(400, error.to_string()),
                        };
                        let _ = write_response(&mut stream, reply);
                    }
                }
            })
        };
        Ok(Self {
            address,
            stopped,
            requests,
            worker: Some(worker),
        })
    }

    pub fn endpoint(&self) -> String {
        format!("http://{}/v1/chat/completions", self.address)
    }

    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(1));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn read_request(stream: &TcpStream) -> io::Result<Request> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "Invalid HTTP request");
    let mut reader = BufReader::new(stream);
    let mut header = String::new();
    let mut header_bytes = 0;
    let mut line = |reader: &mut BufReader<&TcpStream>| -> io::Result<String> {
        header.clear();
        let size = reader.take(8193).read_line(&mut header)?;
        header_bytes += size;
        if size == 0 || size > 8192 || header_bytes > 65536 || !header.ends_with("\r\n") {
            return Err(bad());
        }
        Ok(header.trim_end_matches("\r\n").into())
    };
    let first = line(&mut reader)?;
    let mut fields = first.split_whitespace();
    let method = fields.next().ok_or_else(bad)?.into();
    let path = fields.next().ok_or_else(bad)?.into();
    if !matches!(fields.next(), Some("HTTP/1.1" | "HTTP/1.0")) || fields.next().is_some() {
        return Err(bad());
    }
    let mut content_length = None;
    loop {
        let header = line(&mut reader)?;
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').ok_or_else(bad)?;
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(bad());
        }
        if name.eq_ignore_ascii_case("content-length") {
            let length = value.trim().parse::<usize>().map_err(|_| bad())?;
            if length > 32 * 1024 * 1024 || content_length.replace(length).is_some() {
                return Err(bad());
            }
        }
    }
    let mut body = vec![0; content_length.unwrap_or(0)];
    reader.read_exact(&mut body)?;
    Ok(Request { method, path, body })
}

fn write_response(stream: &mut TcpStream, response: Response) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {} Qualification\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        response.body.len()
    )?;
    stream.write_all(&response.body)
}
