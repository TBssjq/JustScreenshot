//! 单实例 IPC：第二次运行把「重新截图」转发给已有实例后退出。
//!
//! 纯 std 实现（127.0.0.1 TCP），不引入 single-instance / named-pipe crate。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

pub struct SingleInstance {
    rx: Receiver<()>,
    #[allow(dead_code)] // 诊断/日志用
    port: u16,
}

impl SingleInstance {
    /// 返回 Some 表示自己是第一实例；None 表示已有实例在跑且已通知它重新截图。
    pub fn claim(port: u16) -> Option<Self> {
        let listener = match TcpListener::bind(("127.0.0.1", port)) {
            Ok(l) => l,
            Err(_) => {
                // 端口已被占用 → 认为已有实例
                if let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) {
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                    let _ = stream.write_all(b"capture\n");
                }
                log::info!("已有实例在运行，已转发重新截图请求");
                return None;
            }
        };
        let _ = listener.set_nonblocking(false);
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("just-screenshot-ipc".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    match stream {
                        Ok(mut s) => {
                            let mut buf = [0u8; 64];
                            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                            let _ = s.read(&mut buf);
                            if tx.send(()).is_err() {
                                break;
                            }
                        }
                        Err(_) => continue,
                    }
                }
            })
            .ok()?;
        Some(Self { rx, port })
    }

    pub fn poll(&self) -> bool {
        let mut hit = false;
        while self.rx.try_recv().is_ok() {
            hit = true;
        }
        hit
    }

    #[allow(dead_code)]
    pub fn port(&self) -> u16 {
        self.port
    }
}
