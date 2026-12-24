// CSS 资源地址重写：把本地 url(...) 改为资源占位并返回引用的资源路径。

use crate::css::CssUrlScan;
use crate::css::scan_css_urls;
use crate::error::CogxError;

use super::ASSET_PLACEHOLDER_PREFIX;
use super::Reference;
use super::classify_reference;
use super::resolve_reference;

/// 改写 CSS 文本里的本地 `url(...)` 为资源占位，并返回引用的资源路径。
///
/// 思路：按公共扫描器定位每段 `url(...)`；仅本地引用改写并收集路径，外部引用原样保留。
pub(super) fn rewrite_css_urls(css: &str, base_dir: &str) -> anyhow::Result<(String, Vec<String>)> {
    let scan = scan_css_urls(css);
    if let CssUrlScan::Malformed { error, .. } = &scan {
        return Err(CogxError::invalid_argument(format!("css {}", error.message())).into());
    }
    let mut output: Vec<u8> = Vec::with_capacity(css.len());
    let mut asset_paths: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    for item in scan.matches() {
        output.extend_from_slice(&css.as_bytes()[cursor..item.start]);
        match classify_reference(&item.value) {
            Reference::Local(raw) => {
                let path = resolve_reference(base_dir, &raw)?;
                if !asset_paths.contains(&path) {
                    asset_paths.push(path.clone());
                }
                output.extend_from_slice(b"url(\"");
                output.extend_from_slice(ASSET_PLACEHOLDER_PREFIX.as_bytes());
                output.extend_from_slice(path.as_bytes());
                output.extend_from_slice(b"\")");
            }
            Reference::External => {
                output.extend_from_slice(&css.as_bytes()[item.start..item.end]);
            }
        }
        cursor = item.end;
    }
    output.extend_from_slice(&css.as_bytes()[cursor..]);
    let rewritten = String::from_utf8(output)
        .map_err(|error| CogxError::internal(format!("css output is not utf-8: {error}")))?;
    Ok((rewritten, asset_paths))
}
