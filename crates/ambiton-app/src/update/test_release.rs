//! Test helper: a release whose file is served by a local web server.

use super::install::Install;
use super::release::{Asset, Release};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};

/// Serves `data` once over HTTP on a local port.
fn serve(data: Vec<u8>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        while lines.next().is_some_and(|l| !l.unwrap().is_empty()) {}
        let length = data.len();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        stream.write_all(&data).unwrap();
    });
    url
}

pub(super) fn release(install: Install, data: &[u8]) -> Release {
    let sha256 = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let asset = Asset {
        name: install.asset().into(),
        url: serve(data.to_vec()),
        sha256,
    };
    Release {
        build: 9,
        notes: String::new(),
        assets: vec![asset],
    }
}
