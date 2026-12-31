// 存储 API 集成测试：覆盖文本/二进制读写、列表、用量、删除与错误码。

mod common;
use anyhow::Context;
use common::PLUGIN_INDEX;
use common::TempEnv;
use common::connect_ws;
use common::extract_bootstrap;
use common::fetch_plugin_token;
use common::http_request;
use common::recv_response;
use common::request;
use common::request_with_payload;
use common::send_request_binary;
use serde_json::json;

// 覆盖：文本与二进制读写、列表排序、用量扣减、删除幂等与错误码。
#[tokio::test]
async fn storage_roundtrip_binary_list_usage_and_errors() -> anyhow::Result<()> {
    let env = TempEnv::create("storage")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let plugin_host = format!("alpha.local.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    let token = bootstrap["token"].as_str().context("token")?.to_string();
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let ready = request(&mut ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(ready["ok"], true);

    // 文本写入与读取
    let write = request(
        &mut ws,
        2,
        &token,
        "storage.write",
        json!({ "path": "notes/a", "content": "42" }),
    )
    .await?;
    assert_eq!(write["ok"], true);
    let read = request(
        &mut ws,
        3,
        &token,
        "storage.read",
        json!({ "path": "notes/a" }),
    )
    .await?;
    assert_eq!(read["data"]["content"], "42");

    // 对象由前端 JSON.stringify 后按文本写入
    let profile = "{\"name\":\"Alice\"}";
    let write = request(
        &mut ws,
        4,
        &token,
        "storage.write",
        json!({ "path": "profile", "content": profile }),
    )
    .await?;
    assert_eq!(write["ok"], true);

    // 二进制写入走二进制请求载荷
    let binary_payload: Vec<u8> = vec![0, 1, 2, 255, 128];
    send_request_binary(
        &mut ws,
        5,
        &token,
        "storage.write",
        json!({ "path": "saves/slot1", "content_type": "binary" }),
        &binary_payload,
    )
    .await?;
    let (write_response, _) = recv_response(&mut ws, 5).await?;
    assert_eq!(write_response["ok"], true);

    // 二进制读取返回二进制响应帧与原始载荷
    let (read_response, payload) = request_with_payload(
        &mut ws,
        6,
        &token,
        "storage.read",
        json!({ "path": "saves/slot1", "response_type": "binary" }),
    )
    .await?;
    assert_eq!(read_response["ok"], true);
    assert_eq!(read_response["data"]["byte_length"], 5);
    assert_eq!(payload, binary_payload);

    // 列目录：按名称升序、目录 size/modified 为 null
    let list = request(&mut ws, 7, &token, "storage.list", json!({ "path": "" })).await?;
    let entries = list["data"]["entries"].as_array().context("entries")?;
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["path"], "notes");
    assert_eq!(entries[0]["is_directory"], true);
    assert!(entries[0]["size"].is_null());
    assert!(entries[0]["modified"].is_null());
    assert_eq!(entries[1]["path"], "profile");
    assert_eq!(entries[1]["is_directory"], false);
    assert_eq!(entries[1]["size"], profile.len() as u64);
    assert_eq!(entries[2]["path"], "saves");
    assert_eq!(list["data"]["truncated"], false);

    let sub_list = request(
        &mut ws,
        8,
        &token,
        "storage.list",
        json!({ "path": "saves" }),
    )
    .await?;
    assert_eq!(sub_list["data"]["entries"][0]["path"], "saves/slot1");
    assert_eq!(sub_list["data"]["entries"][0]["size"], 5);

    // usage 与写入字节一致
    let expected_used = 2 + profile.len() as u64 + 5;
    let usage = request(&mut ws, 9, &token, "storage.usage", json!({})).await?;
    assert_eq!(usage["data"]["used"], expected_used);
    assert_eq!(usage["data"]["quota"], 1024 * 1024 * 1024u64);

    // 删除目录递归并扣减占用；删不存在幂等
    let deleted = request(
        &mut ws,
        10,
        &token,
        "storage.delete",
        json!({ "path": "saves" }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    let deleted_again = request(
        &mut ws,
        11,
        &token,
        "storage.delete",
        json!({ "path": "saves" }),
    )
    .await?;
    assert_eq!(deleted_again["ok"], true);
    let usage = request(&mut ws, 12, &token, "storage.usage", json!({})).await?;
    assert_eq!(usage["data"]["used"], expected_used - 5);

    // 错误码：读不存在 NOT_FOUND，越界路径与删根 INVALID_ARGUMENT
    let missing = request(
        &mut ws,
        13,
        &token,
        "storage.read",
        json!({ "path": "saves/slot1" }),
    )
    .await?;
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["error"]["code"], "NOT_FOUND");

    let escape = request(
        &mut ws,
        14,
        &token,
        "storage.write",
        json!({ "path": "../escape", "content": "x" }),
    )
    .await?;
    assert_eq!(escape["error"]["code"], "INVALID_ARGUMENT");

    let root_delete = request(&mut ws, 15, &token, "storage.delete", json!({ "path": "" })).await?;
    assert_eq!(root_delete["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}

// 覆盖：空载荷写入、非 UTF-8 文本读取报错、内容类型与二进制载荷的互斥校验。
#[tokio::test]
async fn storage_payload_validation_and_non_utf8_text_errors() -> anyhow::Result<()> {
    let env = TempEnv::create("storage-edge")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let token = fetch_plugin_token(port, "alpha").await?;
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let ready = request(&mut ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(ready["ok"], true);

    // 空二进制载荷是一次合法写入，读回长度为 0
    send_request_binary(
        &mut ws,
        2,
        &token,
        "storage.write",
        json!({ "path": "empty", "content_type": "binary" }),
        &[],
    )
    .await?;
    let (response, _) = recv_response(&mut ws, 2).await?;
    assert_eq!(response["ok"], true);
    let (response, payload) = request_with_payload(
        &mut ws,
        3,
        &token,
        "storage.read",
        json!({ "path": "empty", "response_type": "binary" }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    assert_eq!(response["data"]["byte_length"], 0);
    assert!(payload.is_empty());

    // 非 UTF-8 字节按文本读取返回 INVALID_ARGUMENT（提示改用二进制），按二进制仍可拿回原始字节
    send_request_binary(
        &mut ws,
        4,
        &token,
        "storage.write",
        json!({ "path": "raw.bin", "content_type": "binary" }),
        &[0xff, 0xfe, 0x00],
    )
    .await?;
    let (response, _) = recv_response(&mut ws, 4).await?;
    assert_eq!(response["ok"], true);
    let response = request(
        &mut ws,
        5,
        &token,
        "storage.read",
        json!({ "path": "raw.bin" }),
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    let message = response["error"]["message"].as_str().unwrap_or("");
    assert!(message.contains("UTF-8"));
    let (response, payload) = request_with_payload(
        &mut ws,
        6,
        &token,
        "storage.read",
        json!({ "path": "raw.bin", "response_type": "binary" }),
    )
    .await?;
    assert_eq!(response["data"]["byte_length"], 3);
    assert_eq!(payload, vec![0xff, 0xfe, 0x00]);

    // 文本写入不能携带二进制载荷，二进制写入不能带 content 字段
    send_request_binary(
        &mut ws,
        7,
        &token,
        "storage.write",
        json!({ "path": "a", "content": "x" }),
        b"y",
    )
    .await?;
    let (response, _) = recv_response(&mut ws, 7).await?;
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    let response = request(
        &mut ws,
        8,
        &token,
        "storage.write",
        json!({ "path": "b", "content_type": "binary", "content": "x" }),
    )
    .await?;
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");

    // 二进制载荷只能给 storage.write
    send_request_binary(
        &mut ws,
        9,
        &token,
        "events.emit",
        json!({ "event": "e" }),
        b"y",
    )
    .await?;
    let (response, _) = recv_response(&mut ws, 9).await?;
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");

    // 未知 content_type / response_type 一律拒绝，且先校验参数再碰磁盘
    let response = request(
        &mut ws,
        10,
        &token,
        "storage.write",
        json!({ "path": "c", "content_type": "xml", "content": "x" }),
    )
    .await?;
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    let response = request(
        &mut ws,
        11,
        &token,
        "storage.read",
        json!({ "path": "missing", "response_type": "xml" }),
    )
    .await?;
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}
