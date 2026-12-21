use std::collections::HashMap;
use std::io::Write;

use anyhow::Context;
use serde_json::Value;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

pub struct RawResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl RawResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(|value| value.as_str())
    }

    pub fn body_text(&self) -> anyhow::Result<String> {
        Ok(String::from_utf8(self.body.clone())?)
    }
}

pub async fn http_request(
    port: u16,
    method: &str,
    host: Option<&str>,
    path: &str,
    headers: &[(&str, &str)],
) -> anyhow::Result<RawResponse> {
    http_request_with_body(port, method, host, path, headers, &[]).await
}

/// 带请求体的 HTTP 请求辅助：按 Content-Length 发送字节后读取完整响应。
pub async fn http_request_with_body(
    port: u16,
    method: &str,
    host: Option<&str>,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> anyhow::Result<RawResponse> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let mut request = format!("{method} {path} HTTP/1.1\r\n");
    if let Some(value) = host {
        request.push_str(&format!("Host: {value}\r\n"));
    }
    request.push_str("Connection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await?;
    stream.write_all(body).await?;
    let mut buffer: Vec<u8> = Vec::new();
    loop {
        let mut chunk = [0u8; 4096];
        match stream.read(&mut chunk).await {
            Ok(0) => break,
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            // 服务端提前拒绝未读完的请求体时可能发送 RST，按连接结束处理已收到的响应。
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(error) => return Err(error.into()),
        }
    }
    parse_response(&buffer)
}

/// 用内存 zip writer 打包测试插件包，返回完整 zip 字节。
pub fn build_zip_bytes(entries: &[(&str, &[u8])]) -> anyhow::Result<Vec<u8>> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = zip::ZipWriter::new(cursor);
    let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
    for (name, content) in entries {
        if name.ends_with('/') {
            writer.add_directory(*name, options)?;
            continue;
        }
        writer.start_file(*name, options)?;
        writer.write_all(content)?;
    }
    let cursor = writer.finish()?;
    Ok(cursor.into_inner())
}

pub fn parse_response(buffer: &[u8]) -> anyhow::Result<RawResponse> {
    let header_end = buffer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .context("response missing header terminator")?;
    let header_text = String::from_utf8(buffer[..header_end].to_vec())?;
    let mut body = buffer[header_end + 4..].to_vec();
    let mut lines = header_text.split("\r\n");
    let status_line = match lines.next() {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing status line")),
    };
    let mut status_parts = status_line.split_whitespace();
    let _version = status_parts.next();
    let status_text = match status_parts.next() {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing status code")),
    };
    let status = status_text.parse::<u16>()?;
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    if let Some(encoding) = headers.get("transfer-encoding")
        && encoding.contains("chunked")
    {
        body = decode_chunked(&body)?;
    }
    Ok(RawResponse {
        status,
        headers,
        body,
    })
}

pub fn decode_chunked(data: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut output: Vec<u8> = Vec::new();
    let mut index = 0usize;
    while index < data.len() {
        let relative = match data[index..]
            .windows(2)
            .position(|window| window == b"\r\n")
        {
            Some(value) => value,
            None => break,
        };
        let line_end = index + relative;
        let line = String::from_utf8(data[index..line_end].to_vec())?;
        let size_part = match line.split(';').next() {
            Some(value) => value.trim(),
            None => "",
        };
        let size = usize::try_from(u64::from_str_radix(size_part, 16)?)?;
        index = line_end + 2;
        if size == 0 {
            break;
        }
        let end = index + size;
        if end > data.len() {
            break;
        }
        output.extend_from_slice(&data[index..end]);
        index = end + 2;
    }
    Ok(output)
}

pub fn extract_bootstrap(html: &str) -> anyhow::Result<Value> {
    let marker = "<script id=\"cogx-bootstrap\" type=\"application/json\">";
    let start = html.find(marker).context("bootstrap script not found")?;
    let rest = &html[start + marker.len()..];
    let end = rest
        .find("</script>")
        .context("bootstrap script not closed")?;
    Ok(serde_json::from_str(&rest[..end])?)
}
