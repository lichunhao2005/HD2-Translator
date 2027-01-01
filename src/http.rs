use crate::win::wide;
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};

const FAILED: &str = "网络连接失败";
const TIMEOUT: &str = "网络请求超时";

struct Handle(usize);
impl Handle {
    fn new(raw: *mut std::ffi::c_void) -> Result<Self, String> {
        if raw.is_null() {
            Err(FAILED.into())
        } else {
            Ok(Self(raw as _))
        }
    }
    fn option(&self, option: u32, value: u32) -> Result<(), String> {
        if unsafe { WinHttpSetOption(self.0 as _, option, (&value as *const u32).cast(), 4) } == 0 {
            return Err(FAILED.into());
        }
        Ok(())
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0 as _);
        }
    }
}

// 同步 WinHTTP：每次请求独立句柄，复用连接，最后释放会话。拒绝重定向。
pub struct Connection {
    connection: Handle,
    _session: Handle,
    flags: u32,
}

impl Connection {
    pub fn open(host: &str, port: u16) -> Result<Self, String> {
        let flags = match (host, port) {
            ("api.deepseek.com", 443) => WINHTTP_FLAG_SECURE,
            #[cfg(test)]
            ("127.0.0.1", _) => 0,
            _ => return Err("不支持的服务地址".into()),
        };
        unsafe {
            let session = Handle::new(WinHttpOpen(
                wide("HD2 Input/3.0").as_ptr(),
                if flags==0 {WINHTTP_ACCESS_TYPE_NO_PROXY} else {WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY},
                null(),
                null(),
                0,
            ))?;
            if WinHttpSetTimeouts(session.0 as _, 5000, 5000, 5000, 10000) == 0 {
                return Err(FAILED.into());
            }
            session.option(WINHTTP_OPTION_CONNECT_RETRIES, 1)?;
            session.option(WINHTTP_OPTION_MAX_CONNS_PER_SERVER, 4)?;
            let connection =
                Handle::new(WinHttpConnect(session.0 as _, wide(host).as_ptr(), port, 0))?;
            Ok(Self {
                connection,
                _session: session,
                flags,
            })
        }
    }

    pub fn send(
        &self,
        path: &str,
        headers: &str,
        body: &[u8],
        active: impl Fn() -> bool,
    ) -> Result<(u32, Vec<u8>), String> {
        let start = Instant::now();
        let method = if body.is_empty() { "GET" } else { "POST" };
        let headers = wide(headers);
        unsafe {
            let req = Handle::new(WinHttpOpenRequest(
                self.connection.0 as _,
                wide(method).as_ptr(),
                wide(path).as_ptr(),
                null(),
                null(),
                null(),
                self.flags,
            ))?;
            req.option(
                WINHTTP_OPTION_DISABLE_FEATURE,
                WINHTTP_DISABLE_REDIRECTS
                    | WINHTTP_DISABLE_COOKIES
                    | WINHTTP_DISABLE_AUTHENTICATION,
            )?;
            let request = req.0 as *mut std::ffi::c_void;
            let len = u32::try_from(body.len()).map_err(|_| "请求过长")?;
            if !active() {
                return Err("请求已取消".into());
            }
            if WinHttpSendRequest(
                request,
                headers.as_ptr(),
                (headers.len() - 1) as _,
                body.as_ptr().cast(),
                len,
                len,
                0,
            ) == 0
            {
                return Err(if GetLastError() == ERROR_WINHTTP_TIMEOUT {
                    TIMEOUT
                } else {
                    FAILED
                }
                .into());
            }
            let remaining = || {
                10000u32
                    .saturating_sub(start.elapsed().as_millis() as u32)
                    .max(1)
            };
            req.option(WINHTTP_OPTION_RECEIVE_TIMEOUT, remaining())?;
            if WinHttpReceiveResponse(request, null_mut()) == 0 {
                return Err(if GetLastError() == ERROR_WINHTTP_TIMEOUT {
                    TIMEOUT
                } else {
                    FAILED
                }
                .into());
            }
            let mut code = 0u32;
            if WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut code as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ) == 0
            {
                return Err(FAILED.into());
            }
            let mut data = vec![];
            let mut chunk = [0u8; 8192];
            loop {
                if start.elapsed() >= Duration::from_secs(10) {
                    return Err(TIMEOUT.into());
                }
                req.option(WINHTTP_OPTION_RECEIVE_TIMEOUT, remaining())?;
                let mut n = 0;
                if WinHttpReadData(request, chunk.as_mut_ptr().cast(), chunk.len() as _, &mut n)
                    == 0
                {
                    return Err(if GetLastError() == ERROR_WINHTTP_TIMEOUT {
                        TIMEOUT
                    } else {
                        FAILED
                    }
                    .into());
                }
                if n == 0 {
                    break;
                }
                if data.len() + n as usize > 1024 * 1024 {
                    return Err("响应过大".into());
                }
                data.extend_from_slice(&chunk[..n as usize]);
            }
            Ok((code, data))
        }
    }
}
#[test]
fn local_transport() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let client = Connection::open("127.0.0.1", port).unwrap();
    assert!(client.send("/cancelled", "", b"{}", || false).is_err());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.ends_with(b"\r\n\r\n{}") {
            let size = stream.read(&mut buf).unwrap();
            assert!(size > 0 && request.len() < 8192);
            request.extend_from_slice(&buf[..size]);
        }
        assert!(request.starts_with(b"POST /fixture HTTP/1.1"));
        stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: /blocked\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").unwrap();
    });
    let (status, data) = client
        .send(
            "/fixture",
            "Content-Type: application/json\r\n",
            b"{}",
            || true,
        )
        .unwrap();
    worker.join().unwrap();
    assert_eq!((status, data), (302, b"{}".to_vec()));
}
