// 集成测试共享辅助：临时环境、HTTP/WS 请求与日志读取。
#![allow(dead_code, unused_imports)]

mod env;
mod http;
mod logs;
mod ws;

pub use env::TempEnv;
pub use http::RawResponse;
pub use http::build_zip_bytes;
pub use http::decode_chunked;
pub use http::extract_bootstrap;
pub use http::http_request;
pub use http::http_request_with_body;
pub use http::parse_response;
pub use logs::count_log_records;
pub use logs::has_error_log;
pub use logs::has_log_record;
pub use logs::read_startup_logs;
pub use logs::read_system_logs;
pub use ws::WsStream;
pub use ws::connect_ws;
pub use ws::fetch_plugin_token;
pub use ws::plugin_host;
pub use ws::recv_json;
pub use ws::recv_response;
pub use ws::recv_wire;
pub use ws::request;
pub use ws::request_with_binary_payload;
pub use ws::request_with_payload;
pub use ws::send_request;
pub use ws::send_request_binary;
pub use ws::send_wire;

pub const PLUGIN_INDEX: &str =
    "<!DOCTYPE html><html><head><title>Plugin</title></head><body><h1>Plugin</h1></body></html>";
